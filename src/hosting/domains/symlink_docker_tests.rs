//! The rendered vhosts in a real nginx (`nginx:stable`): a customer's links to another customer's
//! files are refused wherever they sit, the customer's own release and shared links are served.
//! `cargo test symlinks_in_a_real_nginx -- --ignored` (needs Docker).

use std::{fs, path::Path, process::Command};

use super::*;

struct Nginx(String);

impl Drop for Nginx {
    fn drop(&mut self) {
        let _ = docker(&["rm", "-f", "-v", &self.0]);
    }
}

fn docker(args: &[&str]) -> (bool, String) {
    let out = Command::new("docker").args(args).output().unwrap();
    let text = [out.stdout, out.stderr].concat();
    (
        out.status.success(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

impl Nginx {
    fn sh(&self, script: &str) -> String {
        let (ok, out) = docker(&["exec", &self.0, "sh", "-euc", script]);
        assert!(ok, "{script}\n{out}");
        out
    }

    /// `<status> <body>` of one request.
    fn get(&self, host: &str, path: &str) -> String {
        self.sh(&format!(
            "curl -s -o /tmp/body -w '%{{http_code}} ' -H 'Host: {host}' 'http://127.0.0.1{path}'; cat /tmp/body"
        ))
    }
}

fn conf(name: &str, docroot: &str) -> DomainConf {
    DomainConf {
        key: None,
        name: name.into(),
        main: "a.test".into(),
        sys_user: "m1".into(),
        target: Target::Files {
            docroot: docroot.into(),
        },
        www: false,
        hosts: Vec::new(),
        force_https: false,
        hsts: false,
        http3: false,
        cert: None,
        suspended: false,
        php: false,
        app: None,
        webmail: false,
        webmail_cert: None,
        site: Default::default(),
        access_log_query: Default::default(),
        tailnet_only: false,
    }
}

#[test]
#[ignore = "requires Docker (nginx:stable)"]
fn symlinks_in_a_real_nginx() {
    let root = Path::new("/tmp").join(format!("mt-oss-fixsys-symlinks-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let vhosts = root.join("vhosts");
    for dir in ["a.test/httpdocs", "b.test/httpdocs", "a.test/custom/public"] {
        fs::create_dir_all(vhosts.join(dir)).unwrap();
    }
    fs::create_dir_all(root.join("tls/challenges")).unwrap();
    let cfg = HostingConfig {
        vhosts_root: vhosts.clone(),
        nginx_sites: root.join("sites"),
        tls_dir: root.join("tls"),
        php_pool_dir: root.join("pool").display().to_string(),
        ..HostingConfig::dev()
    };
    fs::write(vhosts.join("a.test/httpdocs/index.html"), "a-index").unwrap();
    fs::write(vhosts.join("b.test/httpdocs/secret.txt"), "b-secret").unwrap();
    fs::write(vhosts.join("b.test/httpdocs/secret.css"), "b-secret").unwrap();
    fs::write(root.join("tls/challenges/token"), "challenge").unwrap();
    let mut assets = conf("assets.test", "httpdocs");
    assets.site.asset_cache = options::AssetCache::Sensible;
    assets.site.url_mode = options::UrlMode::CleanUrls;
    let mut app = conf("app.test", "httpdocs");
    app.app = Some(AppProxy {
        port: 20001,
        static_fallback: true,
        routes: vec![],
    });
    let sites = [
        conf("a.test", "httpdocs"),
        conf("custom.test", "custom/public"),
        assets,
        app,
    ];
    let rendered: Vec<(String, String)> = sites
        .iter()
        .map(|c| (c.name.clone(), render(&cfg, c).unwrap()))
        .collect();
    apply(&cfg, &rendered).unwrap();
    fs::write(
        root.join("nginx.conf"),
        format!(
            "user www-data;\nevents {{}}\nhttp {{ include {}/sites/*.conf; }}\n",
            root.display()
        ),
    )
    .unwrap();

    let nginx = Nginx(format!("mt-oss-fixsys-nginx-{}", std::process::id()));
    let image = std::env::var("METRIAL_TEST_NGINX_IMAGE").unwrap_or_else(|_| "nginx:stable".into());
    let (ok, out) = docker(&["run", "-d", "--name", &nginx.0, &image, "sleep", "600"]);
    assert!(ok, "{out}");
    let r = root.display();
    nginx.sh(&format!("mkdir -p {r}"));
    let (ok, out) = docker(&["cp", &format!("{r}/."), &format!("{}:{r}", nginx.0)]);
    assert!(ok, "{out}");
    let _ = fs::remove_dir_all(&root);
    let a = format!("{r}/vhosts/a.test");
    let b = format!("{r}/vhosts/b.test");
    // Ownership as on a server: homes `m<id>:www-data` 0750 in root-owned folders.
    nginx.sh(&format!(
        "useradd -M m1; useradd -M m2
         chown -R root:root {r}; chmod -R go+rX {r}
         chown -R m1:www-data {a}; chown -R m2:www-data {b}
         chmod -R u=rwX,g=rX,o= {a} {b}
         nginx -c {r}/nginx.conf"
    ));
    let as_m1 = |script: &str| nginx.sh(&format!("su -s /bin/sh m1 -c \"cd {a} && {script}\""));
    // 404 from `try_files`, 403 from the static handler, 502 from the app fallback (no app runs).
    let refused = |host: &str, path: &str| {
        let answer = nginx.get(host, path);
        assert!(
            ["403 ", "404 ", "502 "]
                .iter()
                .any(|s| answer.starts_with(s))
                && !answer.contains("b-secret"),
            "{host}{path}: {answer}"
        );
    };

    assert_eq!(nginx.get("a.test", "/"), "200 a-index");
    assert_eq!(
        nginx.get("a.test", "/.well-known/acme-challenge/token"),
        "200 challenge"
    );
    // A link below the docroot.
    as_m1(&format!("ln -s {b}/httpdocs/secret.txt httpdocs/steal.txt"));
    refused("a.test", "/steal.txt");

    // The docroot itself replaced by a link to the other tenant's.
    as_m1(&format!("mv httpdocs real && ln -s {b}/httpdocs httpdocs"));
    for (host, path) in [
        ("a.test", "/secret.txt"),
        ("assets.test", "/secret.css"),
        ("assets.test", "/secret.txt"),
        ("app.test", "/secret.txt"),
    ] {
        refused(host, path);
    }
    // The former setting served it: the attack is real.
    nginx.sh(&format!(
        "cp {r}/sites/a.test.conf /tmp/a.conf
         sed -i 's|disable_symlinks .*;|disable_symlinks if_not_owner from=$document_root;|' {r}/sites/a.test.conf
         nginx -c {r}/nginx.conf -s reload; sleep 1"
    ));
    assert_eq!(nginx.get("a.test", "/secret.txt"), "200 b-secret");
    nginx.sh(&format!(
        "cp /tmp/a.conf {r}/sites/a.test.conf; nginx -c {r}/nginx.conf -s reload; sleep 1"
    ));
    refused("a.test", "/secret.txt");

    // A folder on the way to a custom docroot.
    as_m1(&format!("rm -r custom && mkdir p && ln -s {b} custom"));
    refused("custom.test", "/secret.txt");
    as_m1(&format!(
        "rm custom && mkdir custom && ln -s {b}/httpdocs custom/public"
    ));
    refused("custom.test", "/secret.txt");

    // Atomic releases and shared folders of the site itself: `httpdocs -> releases/<n>`,
    // switched by renaming a link over it, `uploads` inside each release pointing to `shared`.
    as_m1(
        "rm httpdocs && mkdir -p shared/uploads releases/1 releases/2 && \
         echo one > releases/1/index.html && echo two > releases/2/index.html && \
         echo file > shared/uploads/f.txt && \
         ln -s ../../shared/uploads releases/1/uploads && \
         ln -s ../../shared/uploads releases/2/uploads && ln -s releases/1 httpdocs && \
         chmod -R g+rX shared releases",
    );
    assert_eq!(nginx.get("a.test", "/"), "200 one\n");
    assert_eq!(nginx.get("a.test", "/uploads/f.txt"), "200 file\n");
    as_m1("ln -s releases/2 next && mv -T next httpdocs");
    assert_eq!(nginx.get("a.test", "/"), "200 two\n");
    assert_eq!(nginx.get("assets.test", "/uploads/f.txt"), "200 file\n");
    // A home-relative link that leaves the site is still refused.
    as_m1("ln -sfn ../../b.test/httpdocs releases/2/uploads");
    refused("a.test", "/uploads/secret.txt");
}
