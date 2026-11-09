use super::super::parse::translate as file;
use crate::hosting::security::rewrite::{RewriteRule, validate_all};

const BERATUNG: &str = include_str!("../fixtures/wp-hide-mytheme.htaccess");
const COZYSTAY: &str = include_str!("../fixtures/wp-hide-cozystay.htaccess");

fn described(rules: &[(RewriteRule, String)]) -> Vec<String> {
    rules.iter().map(|(r, _)| r.describe()).collect()
}

fn apply(rules: &[(RewriteRule, String)], uri: &str, args: &str) -> Option<String> {
    let rules: Vec<RewriteRule> = rules.iter().map(|(r, _)| r.clone()).collect();
    crate::hosting::security::rewrite::tests::matcher::apply(&rules, uri, args).map(|(_, t)| t)
}

#[test]
fn wp_hide_mytheme_translates_completely() {
    let t = file("httpdocs/.htaccess", "/", BERATUNG);
    assert!(t.rules.is_empty(), "{:?}", t.rules);
    assert!(t.review.is_empty(), "{:#?}", t.review);
    assert_eq!(
        described(&t.rewrites),
        vec![
            "regex ^/acmetheme/hidden-style-file.css -> /wp-content/plugins/wp-hide-security-enhancer-pro/router/file-process.php?action=style-clean&file_path=/wp-content/themes/mytheme/style.css&blog_id=1",
            "regex ^/acmetheme/(.+) -> /wp-content/themes/mytheme/$1",
            "regex ^/([_0-9a-zA-Z-]+/)?secret-login.php(.*) -> /wp-login.php$2",
            "regex ^/([_0-9a-zA-Z-]+/)?wp-login.php -> /index.php?wph-throw-404 (drop query)",
            "regex ^.*/bi-admin$ -> /bi-admin/ (301)",
            "regex ^/([_0-9a-zA-Z-]+/)?bi-admin/(.*) -> /wp-admin/$2",
            "regex ^/wp-admin(.+) -> /index.php?wph-throw-404 (drop query)",
        ]
    );
    assert_eq!(t.rewrites[0].1, "httpdocs/.htaccess:11");
    // The second rule for the same style file is never reached in Apache either.
    assert_eq!(t.skipped.len(), 1, "{:?}", t.skipped);
    assert!(t.skipped[0].contains("never reached"));
    validate_all(
        &t.rewrites
            .iter()
            .map(|(r, _)| r.clone())
            .collect::<Vec<_>>(),
    )
    .unwrap();
}

#[test]
fn wp_hide_cozystay_translates_and_reviews_the_bot_block() {
    let t = file("httpdocs/.htaccess", "/", COZYSTAY);
    assert!(t.rules.is_empty());
    // The user-agent/IP condition block is the only thing a human must look at.
    assert_eq!(t.review.len(), 4, "{:#?}", t.review);
    assert!(t.review[0].contains("%{HTTP_COOKIE}"));
    assert!(t.review[3].contains("router/empty.html"));
    let d = described(&t.rewrites);
    for want in [
        "regex ^/bitemp/(.+) -> /wp-content/themes/cozystay/$1",
        "regex ^/bicore/(.+) -> /wp-content/plugins/cozystay-core/$1",
        "regex ^/buildp/(.+) -> /wp-content/plugins/elementor-pro/$1",
        "regex ^/build/(.+) -> /wp-content/plugins/elementor/$1",
        "regex ^/plug/(.+) -> /wp-content/plugins/$1",
        "regex ^/wp-content/plugins(.+) -> /index.php?wph-throw-404 (drop query)",
        "regex ^/incs/(.+) -> /wp-includes/$1",
        "regex ^/wp-includes(.+) -> /index.php?wph-throw-404 (drop query)",
        "regex ^/media/(.+) -> /wp-content/uploads/$1",
        "regex ^/wp-content/uploads/(.+) -> /media/$1 (301)",
        "regex ^/api-json/?$ -> /index.php?rest_route=/",
        "regex ^/api-json/(.*)? -> /index.php?rest_route=/$1",
        "regex ^/([_0-9a-zA-Z-]+/)?secret-login(.*) -> /wp-login.php$2",
        "regex ^/confiles/(.+) -> /wp-content/$1",
        "regex ^/wp-content/(.+) -> /index.php?wph-throw-404 (drop query)",
    ] {
        assert!(d.iter().any(|x| x == want), "{want}\n{d:#?}");
    }
    assert_eq!(t.rewrites.len(), 23, "{d:#?}");
    let rules = &t.rewrites;
    validate_all(&rules.iter().map(|(r, _)| r.clone()).collect::<Vec<_>>()).unwrap();
    // Where requests go, as Apache sent them.
    for (uri, args, want) in [
        (
            "/bitemp/assets/app.js",
            "ver=2",
            Some("/wp-content/themes/cozystay/assets/app.js?ver=2"),
        ),
        (
            "/bitemp/bistyle.css",
            "",
            Some(
                "/wp-content/plugins/wp-hide-security-enhancer-pro/router/file-process.php?action=style-clean&file_path=/wp-content/themes/cozystay/style.css&blog_id=1",
            ),
        ),
        (
            "/build/js/frontend.min.js",
            "",
            Some("/wp-content/plugins/elementor/js/frontend.min.js"),
        ),
        (
            "/buildp/css/x.css",
            "",
            Some("/wp-content/plugins/elementor-pro/css/x.css"),
        ),
        (
            "/media/2025/01/a.jpg",
            "",
            Some("/wp-content/uploads/2025/01/a.jpg"),
        ),
        (
            "/wp-content/uploads/2025/01/a.jpg",
            "",
            Some("/media/2025/01/a.jpg"),
        ),
        (
            "/wp-content/plugins/x/y.js",
            "",
            Some("/index.php?wph-throw-404"),
        ),
        (
            "/wp-content/themes/cozystay/style.css",
            "",
            Some("/index.php?wph-throw-404"),
        ),
        (
            "/incs/js/jquery/jquery.min.js",
            "ver=3",
            Some("/wp-includes/js/jquery/jquery.min.js?ver=3"),
        ),
        ("/wp-includes/js/x.js", "", Some("/index.php?wph-throw-404")),
        ("/api-json/", "", Some("/index.php?rest_route=/")),
        (
            "/api-json/wp/v2/pages",
            "per_page=5",
            Some("/index.php?rest_route=/wp/v2/pages&per_page=5"),
        ),
        ("/secret-login", "", Some("/wp-login.php")),
        (
            "/secret-login",
            "action=logout",
            Some("/wp-login.php?action=logout"),
        ),
        ("/wp-login.php", "", Some("/index.php?wph-throw-404")),
        ("/bi-admin", "", Some("/bi-admin/")),
        (
            "/bi-admin/post.php",
            "post=1",
            Some("/wp-admin/post.php?post=1"),
        ),
        ("/wp-admin/", "", Some("/index.php?wph-throw-404")),
        (
            "/confiles/languages/x.mo",
            "",
            Some("/wp-content/languages/x.mo"),
        ),
        ("/", "", None),
        ("/rooms/suite/", "", None),
    ] {
        assert_eq!(apply(rules, uri, args).as_deref(), want, "{uri}?{args}");
    }
}

fn one(text: &str) -> super::super::parse::Translation {
    file("h/.htaccess", "/", &format!("RewriteEngine On\n{text}"))
}

#[test]
fn wordpress_rocket_and_gzip_blocks_are_not_rules() {
    let rocket = r#"# BEGIN WP Rocket
<IfModule mod_rewrite.c>
RewriteEngine On
RewriteBase /
RewriteCond %{HTTPS} on [OR]
RewriteCond %{SERVER_PORT} ^443$
RewriteRule .* - [E=WPR_SSL:-https]
RewriteCond %{HTTP:Accept-Encoding} gzip
RewriteRule .* - [E=WPR_ENC:_gzip]
RewriteCond %{REQUEST_METHOD} GET
RewriteCond %{QUERY_STRING} =""
RewriteCond %{HTTP:Cookie} !(wordpress_logged_in_.+|wp-postpass_) [NC]
RewriteCond "%{DOCUMENT_ROOT}/wp-content/cache/wp-rocket/%{HTTP_HOST}%{REQUEST_URI}/index%{ENV:WPR_SSL}%{ENV:WPR_WEBP}.html%{ENV:WPR_ENC}" -f
RewriteRule .* "/wp-content/cache/wp-rocket/%{HTTP_HOST}%{REQUEST_URI}/index%{ENV:WPR_SSL}%{ENV:WPR_WEBP}.html%{ENV:WPR_ENC}" [L]
</IfModule>
# END WP Rocket
<IfModule mod_rewrite.c>
RewriteEngine On
RewriteCond %{HTTP:Accept-encoding} gzip
RewriteCond %{REQUEST_FILENAME}\.gz -s
RewriteRule ^(.*)\.(css|js) $1\.$2\.gz [QSA]
RewriteRule \.css\.gz$ - [T=text/css,E=no-gzip:1]
RewriteRule \.js\.gz$ - [T=text/javascript,E=no-gzip:1]
</IfModule>
# BEGIN WordPress
<IfModule mod_rewrite.c>
RewriteEngine On
RewriteRule .* - [E=HTTP_AUTHORIZATION:%{HTTP:Authorization}]
RewriteBase /
RewriteRule ^index\.php$ - [L]
RewriteCond %{REQUEST_FILENAME} !-f
RewriteCond %{REQUEST_FILENAME} !-d
RewriteRule . /index.php [L]
</IfModule>
# END WordPress
"#;
    let t = file("h/.htaccess", "/", rocket);
    assert!(t.rewrites.is_empty(), "{:?}", t.rewrites);
    assert!(t.review.is_empty(), "{:#?}", t.review);
    assert_eq!(t.skipped.len(), 2, "{:#?}", t.skipped);
    assert!(t.skipped[0].contains("WP Rocket"));
    assert!(t.skipped[1].contains("precompressed"));
}

#[test]
fn flags_conditions_and_targets() {
    // Plain rewrites and redirects, Apache's query rules.
    let t = one(
        "RewriteRule ^shop/(.*)$ /store.php?p=$1 [L]\nRewriteRule ^old$ /new [R=302,L]\nRewriteRule ^a$ https://example.com/b [R=308]\nRewriteRule ^c$ https://example.com/d\nRewriteRule ^e$ /f? [L]\n",
    );
    assert_eq!(
        described(&t.rewrites),
        vec![
            "regex ^/shop/(.*)$ -> /store.php?p=$1 (drop query)",
            "regex ^/old$ -> /new (302)",
            "regex ^/a$ -> https://example.com/b (308)",
            "regex ^/c$ -> https://example.com/d (302)",
            "regex ^/e$ -> /f (drop query)",
        ]
    );
    // Not translatable: reviewed with their conditions.
    for text in [
        "RewriteCond %{HTTPS} off\nRewriteRule ^(.*)$ https://%{HTTP_HOST}%{REQUEST_URI} [L,R=301]\n",
        "RewriteCond %{HTTP_HOST} ^www\\.(.*)$ [NC]\nRewriteRule ^(.*)$ https://%1/$1 [R=301,L]\n",
        "RewriteRule ^x$ /y [NC,L]\n",
        "RewriteRule ^x$ /y [P]\n",
        "RewriteRule ^x$ /y [R=303]\n",
        "RewriteRule wp-login /y [L]\n",
        "RewriteRule !^public /y [L]\n",
        "RewriteRule ^x$ /y;return [L]\n",
        "RewriteRule ^x{2}$ /y [L]\n",
        "RewriteRule ^(?i)x$ /y [L]\n",
        "RewriteRule ^x$ /a/../y [L]\n",
        "RewriteRule ^x$ /y [C]\nRewriteRule ^z$ /w [L]\n",
        "RewriteCond %{QUERY_STRING} ^id=(\\d+)$\nRewriteRule ^p$ /post/%1? [R=301,L]\n",
    ] {
        let t = one(text);
        assert!(t.rewrites.is_empty(), "{text}: {:?}", t.rewrites);
        assert_eq!(
            t.review.len(),
            text.lines().count(),
            "{text}: {:?}",
            t.review
        );
    }
    // The front controller is nginx's try_files, also Laravel's form.
    for text in [
        "RewriteCond %{REQUEST_FILENAME} !-f\nRewriteRule ^ index.php [L]\n",
        "RewriteRule ^(.*)$ index.php?q=$1 [L,QSA]\n",
    ] {
        assert_eq!(one(text), Default::default(), "{text}");
    }
    // A specific path to index.php with a query is a real rewrite, not the front controller.
    assert_eq!(
        described(&one("RewriteRule ^feed$ /index.php?feed=rss2 [L]\n").rewrites),
        vec!["regex ^/feed$ -> /index.php?feed=rss2 (drop query)"]
    );
}

#[test]
fn subfolders_and_rewrite_base() {
    let t = file(
        "h/blog/.htaccess",
        "/blog/",
        "RewriteEngine On\nRewriteRule ^p/(\\d+)$ post.php?id=$1 [QSA,L]\n",
    );
    assert_eq!(
        described(&t.rewrites),
        vec!["regex ^/blog/p/(\\d+)$ -> /blog/post.php?id=$1"]
    );
    let t = file(
        "h/v1.2/.htaccess",
        "/v1.2/",
        "RewriteEngine On\nRewriteBase /api/\nRewriteRule ^(.+)$ run.php?r=$1 [QSA,L]\n",
    );
    assert_eq!(
        described(&t.rewrites),
        vec!["regex ^/v1\\.2/(.+)$ -> /api/run.php?r=$1"]
    );
    // A REQUEST_URI condition in a subfolder must stay inside it.
    let t = file(
        "h/blog/.htaccess",
        "/blog/",
        "RewriteEngine On\nRewriteCond %{REQUEST_URI} /x$\nRewriteRule ^(.*)$ /y [R=301]\n",
    );
    assert!(t.rewrites.is_empty());
    assert_eq!(t.review.len(), 2);
}
