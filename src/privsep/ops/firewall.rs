//! Area `firewall`: the panel's nft table, its state folder (`/var/lib/metrial/security`, root
//! only) and the journal followers that feed brute-force bans. See
//! docs/privilege-separation.md.
//!
//! The helper renders the nft script itself from a validated policy and loads nothing else.
//! The web process keeps what is not privileged: the stored settings, the ban list, the action
//! log (including `firewall.rollback`, recorded once per generation) and the log parsers.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    os::{
        fd::{BorrowedFd, OwnedFd},
        unix::process::CommandExt,
    },
    process::{Command, Stdio},
};

use serde::{Deserialize, Serialize};

use super::{Ctx, Done, Request, no_fds};
use crate::{
    hosting::security::{
        self as sec, Applied, Firewall, State,
        loopback::{self, PortOwner},
        security_dir, valid_ban, valid_generation,
    },
    privsep::{
        Answer, Fault, Host, Kind, account, check::PANEL_USER, session::Held, session::Session,
    },
};

/// Most bans one restore request carries. The web side sends them in chunks that fit the wire
/// frame, so the cap is what the helper accepts in total per request, not what is sent at once.
pub const MAX_RESTORE: usize = 100_000;
/// Entries per request when the web side restores bans (about 40 bytes each in JSON).
pub const RESTORE_CHUNK: usize = 20_000;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Req {
    /// The state folder as `firewall_show` needs it.
    State,
    /// Applies `policy` with the 60 second confirmation window.
    Apply {
        policy: Firewall,
    },
    /// Keeps the change of `generation`.
    Confirm {
        generation: String,
    },
    Ban {
        ip: String,
        seconds: u32,
    },
    Unban {
        ip: String,
    },
    /// Puts running bans back into the kernel sets after a reboot.
    RestoreBans {
        bans: Vec<(String, u32)>,
    },
    /// Follows a journal source (`auth` or `roundcube`): answers with the read end of the
    /// `journalctl` output and a session; closing the session stops the follower.
    Follow {
        source: String,
    },
    /// Replaces the loopback isolation table (`inet metrial_loopback`) with these app ports and
    /// their subscription users, or removes it (`enabled: false`). See docs/security.md.
    Loopback {
        enabled: bool,
        ports: Vec<PortOwner>,
    },
    /// Ends the processes of customers that hold the panel's own port (the helper knows it), so
    /// the panel can start. Answers with their user names.
    FreePanelPort {},
}

pub fn handle(ctx: &Ctx, req: Req, fds: Vec<OwnedFd>) -> Result<Done, Fault> {
    no_fds(&fds)?;
    let system = ctx.hosting.system;
    let dir = security_dir(system);
    match req {
        Req::State => Done::value(&sec::state(&dir, system)?),
        Req::Apply { policy } => {
            policy
                .validate()
                .map_err(|e| Fault::refused("firewall policy", &e.to_string()))?;
            let applied = sec::apply(&dir, system, &policy, |g| sec::arm_rollback(system, g))?;
            Done::value(&applied)
        }
        Req::Confirm { generation } => {
            if !valid_generation(&generation) {
                return Err(Fault::refused("generation", &generation));
            }
            sec::confirm(&dir, &generation)?;
            Done::unit()
        }
        Req::Ban { ip, seconds } => {
            check_ban(&ip, seconds)?;
            sec::ban(&dir, system, &ip, seconds)?;
            Done::unit()
        }
        Req::Unban { ip } => {
            check_ban(&ip, 1)?;
            sec::unban(&dir, system, &ip)?;
            Done::unit()
        }
        Req::RestoreBans { bans } => {
            if bans.len() > MAX_RESTORE {
                return Err(Fault::refused("ban list", &bans.len().to_string()));
            }
            for (ip, seconds) in &bans {
                check_ban(ip, *seconds)?;
            }
            sec::restore_bans(&dir, system, &bans)?;
            Done::unit()
        }
        Req::Follow { source } => follow(ctx, &source),
        Req::Loopback { enabled, ports } => {
            loopback::check(&ports, &crate::hosting::runtime::range_from_env())
                .map_err(|e| Fault::refused("loopback ports", &e.to_string()))?;
            Done::value(&sync_loopback(ctx, &dir, enabled, &ports)?)
        }
        Req::FreePanelPort {} => {
            if !system {
                return Done::value(&Vec::<String>::new());
            }
            Done::value(&sec::ports::evict()?)
        }
    }
}

/// Loads the loopback table for checked `ports` (system mode; development loads nothing). The
/// uids are resolved here: the owner of each port from its account (a port whose account is
/// gone stays guarded without an owner), nginx's worker and the panel's user from this host.
/// The outcome, failures included, is recorded for `doctor`.
fn sync_loopback(
    ctx: &Ctx,
    dir: &std::path::Path,
    enabled: bool,
    ports: &[PortOwner],
) -> Result<loopback::Status, Fault> {
    let mut status = loopback::Status {
        enabled,
        ..Default::default()
    };
    if !ctx.hosting.system {
        return Ok(status);
    }
    // The server's own ports, whatever the setting says; an error must not leave the apps' table out.
    if let Err(e) = sec::ports::load(dir) {
        eprintln!("service ports: {e}");
    }
    let private: BTreeSet<u16> = ports.iter().filter(|p| p.private).map(|p| p.port).collect();
    // An unreadable site folder counts as private: the rules only ever refuse outsiders.
    let tailnet = crate::hosting::tailnet::has_private(&ctx.hosting.nginx_sites).unwrap_or(true);
    let closed = loopback::closed_to_network(&private, tailnet);
    if !enabled {
        let script = format!("{}{closed}", loopback::REMOVE);
        loopback::load(dir, true, Ok(script), status.clone())?;
        return Ok(status);
    }
    let script = (|| -> io::Result<String> {
        let mut guards = BTreeMap::new();
        for p in ports {
            let uid = match account::lookup(&p.user)? {
                None => None,
                // Must be a panel-managed customer account (never root or a system user).
                Some(_) => account::customer(&ctx.hosting, &p.user)?.map(|a| a.uid),
            };
            guards.insert(p.port, uid);
        }
        status.ports = guards.len();
        status.unowned = guards.values().filter(|u| u.is_none()).count();
        let shared = loopback::Shared {
            web: loopback::web_uids(),
            panel: account::ids(PANEL_USER)?.0,
        };
        loopback::render(&guards, &shared, &sec::ports::customers()?)
            .map(|script| format!("{script}{closed}"))
    })();
    loopback::load(dir, true, script, status.clone())?;
    Ok(status)
}

fn check_ban(ip: &str, seconds: u32) -> Result<(), Fault> {
    valid_ban(ip, seconds).map_err(|e| Fault::refused("ban", &format!("{ip} {seconds}: {e}")))
}

/// Starts `journalctl --follow` with the fixed arguments of `source`. Its standard output goes
/// back to the client as a descriptor; the process (and its group) belongs to the session.
fn follow(ctx: &Ctx, source: &str) -> Result<Done, Fault> {
    let args = sec::follow_args(source, || sec::system_uid(sec::WEBMAIL_USER))
        .map_err(|_| Fault::refused("log source", source))?
        .ok_or_else(|| Fault::new(Kind::NotFound, format!("nothing to follow for {source}")))?;
    if !ctx.systemd.enabled {
        return Err(Fault::unavailable(
            "no journal to follow (systemd is not driven in development mode)",
        ));
    }
    // `METRIAL_JOURNALCTL` may be a prefix such as `docker exec <container> journalctl`.
    let mut program = ctx.systemd.journalctl.split_whitespace();
    let mut command = Command::new(program.next().unwrap_or("journalctl"));
    let mut child = command
        .args(program)
        .args(["--follow", "--lines=0", "--output=json"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    let stdout = child.stdout.take().expect("piped stdout");
    Ok(Done::unit()?
        .with_fds(vec![OwnedFd::from(stdout)])
        .with_held(Held::new(child, true)))
}

impl Host {
    pub fn firewall_state(&self) -> Result<State, Fault> {
        self.call(Request::Firewall(Req::State))
    }

    pub fn firewall_apply(&self, policy: &Firewall) -> Result<Applied, Fault> {
        self.call(Request::Firewall(Req::Apply {
            policy: policy.clone(),
        }))
    }

    pub fn firewall_confirm(&self, generation: &str) -> Result<(), Fault> {
        self.call(Request::Firewall(Req::Confirm {
            generation: generation.into(),
        }))
    }

    pub fn firewall_ban(&self, ip: &str, seconds: u32) -> Result<(), Fault> {
        self.call(Request::Firewall(Req::Ban {
            ip: ip.into(),
            seconds,
        }))
    }

    pub fn firewall_unban(&self, ip: &str) -> Result<(), Fault> {
        self.call(Request::Firewall(Req::Unban { ip: ip.into() }))
    }

    pub fn firewall_restore_bans(&self, bans: &[(String, u32)]) -> Result<(), Fault> {
        for chunk in bans.chunks(RESTORE_CHUNK) {
            self.call::<()>(Request::Firewall(Req::RestoreBans {
                bans: chunk.to_vec(),
            }))?;
        }
        Ok(())
    }

    /// Replaces the loopback isolation table (see [`Req::Loopback`]).
    pub fn firewall_loopback(
        &self,
        enabled: bool,
        ports: &[PortOwner],
    ) -> Result<loopback::Status, Fault> {
        self.call(Request::Firewall(Req::Loopback {
            enabled,
            ports: ports.to_vec(),
        }))
    }

    /// Frees the panel's own port from customers' processes (see [`Req::FreePanelPort`]).
    pub fn firewall_free_panel_port(&self) -> Result<Vec<String>, Fault> {
        self.call(Request::Firewall(Req::FreePanelPort {}))
    }

    /// The `journalctl` output of `source` and the session that keeps it running.
    pub fn firewall_follow(&self, source: &str) -> Result<Follower, Fault> {
        let answer: Answer<()> = self.call_with(
            Request::Firewall(Req::Follow {
                source: source.into(),
            }),
            &[] as &[BorrowedFd<'_>],
        )?;
        let mut fds = answer.fds;
        match (fds.pop(), fds.is_empty(), answer.session) {
            (Some(output), true, Some(session)) => Ok(Follower {
                output,
                _session: session,
            }),
            _ => Err(Fault::unavailable("unexpected answer to a follow request")),
        }
    }
}

/// A running follower: read lines from `output`; dropping this stops `journalctl`.
pub struct Follower {
    pub output: OwnedFd,
    _session: Session,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        hosting::{HostingConfig, mail::MailConfig, security::Rule, systemd::SystemdConfig},
        privsep::ops::dispatch,
    };
    use std::{io::Read, sync::Arc};

    fn ctx() -> Ctx {
        Ctx {
            hosting: HostingConfig::dev(),
            systemd: SystemdConfig::dev(),
            mail: MailConfig::from_env(),
        }
    }

    fn run(req: Req) -> Result<Done, Fault> {
        dispatch(&ctx(), Request::Firewall(req), Vec::new())
    }

    fn assert_refused(req: Req) {
        match run(req) {
            Err(f) => assert_eq!(f.kind, Kind::Refused, "{f}"),
            Ok(_) => panic!("accepted"),
        }
    }

    fn good() -> Firewall {
        Firewall {
            enabled: true,
            panel_port: 8443,
            panel_allowlist: vec!["127.0.0.0/8".into()],
            ..Default::default()
        }
    }

    fn with_rule(port: u16, protocol: &str, cidr: &str, action: &str) -> Firewall {
        Firewall {
            rules: vec![Rule {
                port,
                protocol: protocol.into(),
                cidr: cidr.into(),
                action: action.into(),
            }],
            ..good()
        }
    }

    #[test]
    fn invalid_policies_are_refused_before_anything_is_written() {
        for policy in [
            with_rule(80, "tcp", "999.1.1.1/8", "allow"),
            with_rule(80, "tcp", "10.0.0.0/33", "allow"),
            with_rule(80, "tcp", "10.0.0.0/+8", "allow"),
            with_rule(80, "tcp", "10.0.0.1; flush ruleset", "allow"),
            with_rule(0, "tcp", "10.0.0.0/8", "allow"),
            with_rule(80, "icmp", "10.0.0.0/8", "allow"),
            with_rule(80, "tcp", "10.0.0.0/8", "accept\nflush ruleset"),
            with_rule(8443, "tcp", "10.0.0.0/8", "allow"),
            Firewall {
                panel_allowlist: vec![],
                ..good()
            },
            Firewall {
                panel_allowlist: vec!["any".into()],
                ..good()
            },
            Firewall {
                panel_port: 22,
                ..good()
            },
            Firewall {
                panel_port: 0,
                ..good()
            },
            Firewall {
                rules: (0..257)
                    .map(|n| Rule {
                        port: 1000 + n,
                        protocol: "tcp".into(),
                        cidr: "10.0.0.0/8".into(),
                        action: "allow".into(),
                    })
                    .collect(),
                ..good()
            },
        ] {
            assert_refused(Req::Apply { policy });
        }
    }

    #[test]
    fn unknown_fields_and_policies_do_not_deserialize() {
        for body in [
            r#"{"firewall":{"apply":{"policy":{"enabled":true,"mail":true,"panel_port":8443,"panel_allowlist":[],"rules":[],"script":"flush ruleset"}}}}"#,
            r#"{"firewall":{"apply":{"policy":{"enabled":true,"mail":true,"panel_port":8443,"panel_allowlist":[],"rules":[{"port":80,"protocol":"tcp","cidr":"::1","action":"allow","extra":1}]}}}}"#,
            r#"{"firewall":{"ban":{"ip":"1.2.3.4","seconds":60,"script":"x"}}}"#,
            r#"{"firewall":{"flush":null}}"#,
            r#"{"firewall":{"apply":{"policy":{"enabled":true,"mail":true,"panel_port":8443,"panel_allowlist":[],"rules":[{"port":70000,"protocol":"tcp","cidr":"::1","action":"allow"}]}}}}"#,
        ] {
            assert!(serde_json::from_str::<Request>(body).is_err(), "{body}");
        }
    }

    #[test]
    fn bad_bans_generations_and_lists_are_refused() {
        for ip in [
            "1.2.3.4; flush ruleset",
            "1.2.3.4\n",
            "",
            "1.2.3.0/24",
            "all",
            "{ 1.2.3.4 }",
            "::1 timeout 1s",
        ] {
            assert_refused(Req::Ban {
                ip: ip.into(),
                seconds: 60,
            });
            assert_refused(Req::Unban { ip: ip.into() });
            assert_refused(Req::RestoreBans {
                bans: vec![("1.2.3.4".into(), 60), (ip.into(), 60)],
            });
        }
        for seconds in [0, 604_801, 1_000_000_000, u32::MAX] {
            assert_refused(Req::Ban {
                ip: "1.2.3.4".into(),
                seconds,
            });
            assert_refused(Req::RestoreBans {
                bans: vec![("1.2.3.4".into(), seconds)],
            });
        }
        for generation in ["", "abc", "1-2; reboot", "1-2\n", "../1", &"1".repeat(65)] {
            assert_refused(Req::Confirm {
                generation: generation.into(),
            });
        }
        assert_refused(Req::RestoreBans {
            bans: vec![("1.2.3.4".into(), 60); MAX_RESTORE + 1],
        });
    }

    #[test]
    fn follow_sources_are_fixed() {
        for source in ["all", "", "auth\n", "--unit=sshd.service", "AUTH", "kernel"] {
            assert_refused(Req::Follow {
                source: source.into(),
            });
        }
        // `roundcube` without the webmail user: nothing to follow, not an error of the caller.
        if sec::system_uid(sec::WEBMAIL_USER).is_none() {
            let err = run(Req::Follow {
                source: "roundcube".into(),
            })
            .err()
            .unwrap();
            assert_eq!(err.kind, Kind::NotFound);
        }
        // Development mode drives no systemd.
        let err = run(Req::Follow {
            source: "auth".into(),
        })
        .err()
        .unwrap();
        assert_eq!(err.kind, Kind::Unavailable);
    }

    #[test]
    fn descriptors_are_refused() {
        let fd = OwnedFd::from(tempfile::tempfile().unwrap());
        let err = dispatch(&ctx(), Request::Firewall(Req::State), vec![fd])
            .err()
            .unwrap();
        assert_eq!(err.kind, Kind::Refused);
        let fd = OwnedFd::from(tempfile::tempfile().unwrap());
        let err = dispatch(
            &ctx(),
            Request::Firewall(Req::Follow {
                source: "auth".into(),
            }),
            vec![fd],
        )
        .err()
        .unwrap();
        assert_eq!(err.kind, Kind::Refused);
    }

    fn port(port: u16, user: &str) -> PortOwner {
        PortOwner {
            port,
            user: user.into(),
            private: false,
        }
    }

    #[test]
    fn loopback_requests_are_checked_and_development_loads_nothing() {
        for ports in [
            vec![port(22, "m1")],
            vec![port(5432, "m1")],
            vec![port(20001, "root")],
            vec![port(20001, "www-data")],
            vec![port(20001, "m1; flush ruleset")],
            vec![port(20001, "m1"), port(20001, "m2")],
        ] {
            assert_refused(Req::Loopback {
                enabled: true,
                ports: ports.clone(),
            });
            // Checked even when switching it off.
            assert_refused(Req::Loopback {
                enabled: false,
                ports,
            });
        }
        // Development: accepted, nothing rendered into the kernel or the state folder.
        let host = Host::Local(Arc::new(ctx()));
        let status = host
            .firewall_loopback(true, &[port(20001, "m1"), port(20002, "m2")])
            .unwrap();
        assert!(status.enabled && status.error.is_none());
        assert_eq!(status.ports, 0);
    }

    #[test]
    fn loopback_requests_take_no_free_form_fields() {
        for body in [
            r#"{"firewall":{"loopback":{"enabled":true,"ports":[{"port":20001,"user":"m1","uid":0}]}}}"#,
            r#"{"firewall":{"loopback":{"enabled":true,"ports":[],"script":"flush ruleset"}}}"#,
            r#"{"firewall":{"loopback":{"enabled":true,"ports":[{"port":70000,"user":"m1"}]}}}"#,
            r#"{"firewall":{"loopback":{"ports":[]}}}"#,
        ] {
            assert!(serde_json::from_str::<Request>(body).is_err(), "{body}");
        }
        let ok =
            r#"{"firewall":{"loopback":{"enabled":true,"ports":[{"port":20001,"user":"m1"}]}}}"#;
        let req: Request = serde_json::from_str(ok).unwrap();
        assert_eq!(req.name(), "firewall.loopback");
    }

    #[test]
    fn request_names() {
        assert_eq!(Request::Firewall(Req::State).name(), "firewall.state");
        assert_eq!(
            Request::Firewall(Req::Unban { ip: "::1".into() }).name(),
            "firewall.unban"
        );
    }

    /// A `journalctl` that prints its arguments and then waits, like a follower.
    fn fake_journalctl(dir: &std::path::Path) -> String {
        crate::privsep::ops::test_script::write_executable(
            &dir.join("journalctl"),
            "#!/bin/sh\necho \"$@\"\nexec sleep 30\n",
        )
    }

    #[test]
    fn a_follower_streams_and_stops_with_its_session() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = Ctx {
            systemd: SystemdConfig {
                enabled: true,
                journalctl: fake_journalctl(tmp.path()),
                ..SystemdConfig::dev()
            },
            ..ctx()
        };
        let host = Host::Local(Arc::new(ctx));
        let follower = host.firewall_follow("auth").unwrap();
        let mut out = std::fs::File::from(follower.output.try_clone().unwrap());
        let mut line = Vec::new();
        let mut byte = [0u8; 1];
        while out.read(&mut byte).unwrap() == 1 && byte[0] != b'\n' {
            line.push(byte[0]);
        }
        let line = String::from_utf8(line).unwrap();
        assert!(line.starts_with("--follow --lines=0 --output=json --unit=sshd.service"));
        assert!(!line.contains("roundcube"));
        // Dropping the follower kills the process group: the pipe reaches end of file.
        drop(follower);
        let mut rest = Vec::new();
        out.read_to_end(&mut rest).unwrap();
    }
}
