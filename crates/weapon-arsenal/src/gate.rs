//! The one way to run a program of the arsenal: [`clear`] judges, [`Cleared::begin`] logs and
//! gives the command line.
//!
//! Nothing here decides anew. An active program needs a [`Permit`] of the engagement the
//! configuration names, the same as `weapon scan`; its danger is asked of
//! [`Modes::permit`](weapon_core::Modes::permit) and running anything of `modes.orchestrate`. Modelled in
//! `lean/Weapon/Arsenal.lean`.

use std::ffi::OsString;

use chrono::{DateTime, TimeDelta, Utc};
use serde::Serialize;
use serde_json::json;
use weapon_core::audit::{Audit, Begun, Start};
use weapon_core::config::ELEVATE;
use weapon_core::engagement::{Action, Engagement, Permit, Planned};
use weapon_core::Config;

use crate::catalog::{get, none_excluded, Mode, Plan, Tool};
use crate::surroundings::{find, passed};
use crate::target::{written, Target};

/// One run, as it is asked for.
#[derive(Debug, Clone, Serialize)]
pub struct Asked {
    pub tool: String,
    /// As [`Target::list`] reads it.
    pub target: String,
    /// What an active program may do at most. A passive one takes none.
    pub limits: Option<Limits>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Limits {
    /// TCP ports: `80,443,8000-8099`.
    pub ports: String,
    /// Packets per second.
    pub rate: u64,
    /// The run is stopped after this long.
    pub seconds: u64,
    /// Addresses to leave out, besides those the engagement leaves out.
    pub exclude: Vec<String>,
}

/// The right to run one command line once. Only [`clear`] makes one.
#[derive(Debug)]
pub struct Cleared {
    plan: Plan,
    /// What the engagement permits; a passive program needs nothing.
    permit: Option<Permit>,
    env: Vec<(String, String)>,
    audit: Audit,
    caller: String,
}

/// A run whose start is in the log. Whoever runs it logs the end.
#[derive(Debug)]
pub struct Run {
    pub plan: Plan,
    /// The environment of its program, without a home.
    pub env: Vec<(String, String)>,
    /// How long it may take, and when that is over.
    pub limit: Option<(u64, DateTime<Utc>)>,
    pub audit: Audit,
    pub caller: String,
    /// Its line in the log, which waits for its end.
    pub begun: Begun,
}

fn judge(
    cfg: &Config,
    tool: &Tool,
    parts: Target,
    limits: Option<&Limits>,
    now: DateTime<Utc>,
) -> Result<(Plan, Option<Permit>), String> {
    cfg.may_run()?;
    let permitted = cfg.modes.permit(tool.id, tool.danger());
    permitted.map_err(|why| format!("{why}. {ELEVATE}"))?;
    let limits = match (tool.mode, limits) {
        (Mode::Passive, None) if matches!(&parts, Target::Ranges(r) if r.len() > 1) => {
            return Err(format!("`{}` takes one target", tool.id))
        }
        (Mode::Passive, None) => return Ok((tool.plan(&parts, None)?, None)),
        (Mode::Passive, Some(_)) => {
            return Err(format!(
                "`{}` is passive and takes no limits; leave out ports, rate, seconds and exclude",
                tool.id
            ))
        }
        (Mode::Active, None) => {
            return Err(format!(
            "`{}` needs ports, a rate and seconds, such as --ports 80,443 --rate 100 --seconds 60",
            tool.id
        ))
        }
        (Mode::Active, Some(limits)) => limits,
    };
    // An engagement names addresses. Where a name leads is decided later, by somebody else.
    let target = parts.clone().joined();
    let (Target::Ranges(parts), Target::Ranges(ranges)) = (&parts, &target) else {
        return Err(format!("`{}` takes IPv4 addresses, not a name", tool.id));
    };
    // `U:53,80` means other ports to these programs than to an engagement.
    let known = |c: char| c.is_ascii_digit() || c == ',' || c == '-';
    if !limits.ports.chars().all(known) {
        return Err(format!(
            "`{}` takes TCP ports such as 80,8000-8099",
            tool.id
        ));
    }
    let action = Action {
        targets: ranges.iter().map(written).collect(),
        exclude: limits.exclude.clone(),
        ports: limits.ports.clone(),
        rate: limits.rate,
        seconds: limits.seconds,
        offline: false,
    };
    let permit = Engagement::load(&cfg.engagement)?.permit(action, now)?;
    none_excluded(parts, permit.action())?;
    let plan = tool.plan(&target, Some(permit.action()))?;
    permit.covers(&Planned {
        ranges: plan.networks.clone(),
        ports: permit.action().ports.clone(),
        rate: permit.action().rate as f64,
        transmits: true,
        fingerprint: String::new(),
        steps: vec![],
    })?;
    Ok((plan, Some(permit)))
}

/// Judge one run, for a program that will get some of `vars` as its environment. Nothing is
/// started. What is turned down is logged; an unknown or missing program and a target that cannot
/// be read are errors.
pub fn clear(
    cfg: &Config,
    audit: Audit,
    caller: &str,
    asked: &Asked,
    now: DateTime<Utc>,
    vars: impl IntoIterator<Item = (OsString, OsString)>,
) -> Result<Cleared, String> {
    let (tool, target) = (get(&asked.tool)?, Target::parts(&asked.target)?);
    // Only its host would be asked, and what stands behind it left out without a word.
    let judged = match tool.mode {
        Mode::Active if asked.target.contains("://") => {
            Err(format!("`{}` takes IPv4 addresses, not a URL", tool.id))
        }
        _ => judge(cfg, tool, target, asked.limits.as_ref(), now),
    };
    let (mut plan, permit) =
        judged.map_err(|why| audit.refuse("arsenal", caller, json!(asked), why))?;
    let env = passed(vars);
    plan.program = find(tool.program, &env)?;
    Ok(Cleared {
        plan,
        permit,
        env,
        audit,
        caller: caller.into(),
    })
}

impl Cleared {
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    /// Spend it. The clock is asked again, since time may have passed, and a run that cannot
    /// be logged does not start.
    pub fn begin(self, now: DateTime<Utc>) -> Result<Run, String> {
        let permit = self.permit.as_ref();
        permit.map_or(Ok(()), |p| p.in_time(now)).map_err(|why| {
            self.audit
                .refuse("arsenal", &self.caller, json!(self.plan), why)
        })?;
        let seconds = permit.map(|p| p.action().seconds);
        let detail = json!({
            "plan": self.plan,
            "engagement": permit.map(Permit::reference),
            "seconds": seconds,
        });
        let begun = self.audit.begin(Start::Arsenal, &self.caller, detail);
        let begun =
            begun.map_err(|e| format!("not started, the audit log cannot be written: {e}"))?;
        Ok(Run {
            // The permit was asked just now, so the sum is a time and before the engagement ends.
            limit: seconds.map(|s| (s, now + TimeDelta::seconds(s as i64))),
            plan: self.plan,
            env: self.env,
            audit: self.audit,
            caller: self.caller,
            begun,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    const NOW: &str = "2030-01-01T00:00:00Z";

    fn at(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    /// A folder with an engagement, and an elevated configuration that names it.
    fn desk(name: &str) -> (PathBuf, Config) {
        let dir = std::env::temp_dir().join(format!("weapon-gate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let grant = "reference = 'letter 7'\ntargets = ['192.0.2.0/24']\nexclude = ['192.0.2.1']\n\
                     ports = '80,443,U:53'\nrate = 100\nseconds = 60\n\
                     expires = '2030-01-02T00:00:00Z'";
        std::fs::write(dir.join("engagement.toml"), grant).unwrap();
        std::fs::create_dir(dir.join("bin")).unwrap();
        for program in ["nmap", "whois"] {
            let file = dir.join("bin").join(program);
            std::fs::write(&file, "").unwrap();
            let runs = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(&file, runs).unwrap();
        }
        let mut cfg = Config {
            engagement: dir.join("engagement.toml"),
            audit_log: dir.join("audit.jsonl"),
            ..Config::default()
        };
        cfg.modes.elevated = true;
        (dir, cfg)
    }

    fn scan(change: impl Fn(&mut Asked, &mut Limits)) -> Asked {
        let mut limits = Limits {
            ports: "80".into(),
            rate: 100,
            seconds: 60,
            exclude: vec!["192.0.2.4/30".into()],
        };
        let mut asked = Asked {
            tool: "nmap".into(),
            target: "192.0.2.0/29".into(),
            limits: None,
        };
        change(&mut asked, &mut limits);
        asked.limits = Some(limits);
        asked
    }

    fn whois() -> Asked {
        Asked {
            tool: "whois".into(),
            target: "example.com".into(),
            limits: None,
        }
    }

    fn ask(cfg: &Config, asked: &Asked) -> Result<Cleared, String> {
        let path = cfg.audit_log.with_file_name("bin");
        let vars = [("PATH".into(), path.into())];
        let audit = Audit::new(&cfg.audit_log);
        clear(cfg, audit, "test", asked, at(NOW), vars)
    }

    fn log(cfg: &Config) -> Vec<Value> {
        let text = std::fs::read_to_string(&cfg.audit_log).unwrap_or_default();
        let lines = text.lines().map(|l| serde_json::from_str(l).unwrap());
        lines.collect()
    }

    /// Both programs are asked with the limits of the case, and then as a lookup asks them: without any.
    #[test]
    fn a_program_starts_as_its_model_says() {
        let all = include_str!("../../../tests/proof-cases.json");
        let all: Value = serde_json::from_str(all).unwrap();
        let (dir, mut cfg) = desk("model");
        for case in all["starts"].as_array().unwrap() {
            let is = |name: &str| case["in"][name] == true;
            cfg.modes.orchestrate = is("orchestrate");
            cfg.modes.elevated = is("elevated");
            let mut asked = scan(|a, _| {
                // Only the first network is granted.
                let (granted, other) = ("192.0.2.0/29", "198.51.100.0/29");
                a.target = if is("granted") { granted } else { other }.into();
            });
            if !is("active") {
                (asked.tool, asked.target) = (whois().tool, whois().target);
            }
            asked.limits = asked.limits.filter(|_| is("limits"));
            let starts = ask(&cfg, &asked).is_ok();
            asked.limits = None;
            let told = json!({ "starts": starts, "looked_up": ask(&cfg, &asked).is_ok() });
            assert_eq!(told, case["out"], "{case}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_permitted_scan_is_logged_before_it_starts() {
        let (dir, cfg) = desk("whole");
        let cleared = ask(&cfg, &scan(|_, _| ())).unwrap();
        // The engagement's own exclusion is left out as well.
        assert_eq!(cleared.plan().networks, ["192.0.2.0", "192.0.2.2/31"]);
        assert!(log(&cfg).is_empty());
        let list = scan(|a, _| a.target = "192.0.2.7-192.0.2.9,192.0.2.0/31".into());
        let networks = ask(&cfg, &list).unwrap().plan().networks.clone();
        assert_eq!(networks, ["192.0.2.0", "192.0.2.8/31"]);
        let run = cleared.begin(at(NOW)).unwrap();
        assert_eq!(run.limit, Some((60, at("2030-01-01T00:01:00Z"))));
        assert_eq!(run.env[0].0, "PATH");
        let program = dir.join("bin/nmap").display().to_string();
        assert_eq!(run.plan.program, program);
        let log = log(&cfg);
        assert_eq!(log[0]["detail"]["plan"]["program"], program);
        assert_eq!(log[0]["action"], "arsenal.run");
        assert_eq!(log[0]["detail"]["engagement"], "letter 7");
        assert_eq!(log[0]["detail"]["plan"]["argv"][5], "80");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_refusal_says_why_and_is_logged() {
        let (dir, cfg) = desk("refused");
        let cases = [
            (scan(|a, _| a.target = "198.51.100.1".into()), "outside"),
            (scan(|a, _| a.target = "192.0.0.0/16".into()), "outside"),
            (scan(|a, _| a.target = "192.0.2.1".into()), "is excluded"),
            (
                scan(|a, _| a.target = "192.0.2.9,192.0.2.1".into()),
                "every address of 192.0.2.1 is excluded",
            ),
            (
                scan(|a, _| a.target = "http://192.0.2.4/,http://192.0.2.7/".into()),
                "not a URL",
            ),
            (
                scan(|a, _| a.target = "http://192.0.2.4/x 192.0.2.7:80".into()),
                "not a URL",
            ),
            // Not hidden in its neighbour.
            (
                scan(|a, _| a.target = "192.0.2.0,192.0.2.1".into()),
                "every address of 192.0.2.1 is excluded",
            ),
            (
                Asked {
                    target: "192.0.2.8,192.0.2.9".into(),
                    ..whois()
                },
                "takes one target",
            ),
            // One address outside refuses the whole list; none is dropped.
            (
                scan(|a, _| a.target = "192.0.2.8,198.51.100.1".into()),
                "outside",
            ),
            (
                Asked {
                    target: "192.0.2.8,192.0.2.10".into(),
                    ..whois()
                },
                "takes one target",
            ),
            (scan(|a, _| a.target = "example.com".into()), "not a name"),
            (scan(|_, l| l.ports = "22".into()), "not all within"),
            (scan(|_, l| l.ports = "U:53".into()), "takes TCP ports"),
            (scan(|_, l| l.ports = "80 -A".into()), "takes TCP ports"),
            (scan(|_, l| l.ports = String::new()), "not a port"),
            (scan(|_, l| l.rate = 101), "rate"),
            (scan(|_, l| l.rate = 0), "rate"),
            (scan(|_, l| l.seconds = 61), "deadline"),
            (scan(|_, l| l.exclude = vec!["x".into()]), "not a dotted"),
            (
                scan(|a, _| a.tool = "whois".into()),
                "`whois` is passive and takes no limits; leave out ports, rate, seconds and exclude",
            ),
            (
                Asked {
                    tool: "nmap".into(),
                    ..whois()
                },
                "`nmap` needs ports, a rate and seconds, such as --ports 80,443 --rate 100 --seconds 60",
            ),
        ];
        for (asked, wanted) in &cases {
            let why = ask(&cfg, asked).unwrap_err();
            assert!(why.contains(wanted), "{why} / {wanted}");
        }
        let log = log(&cfg);
        assert_eq!(log.len(), cases.len());
        assert!(log.iter().all(|l| l["action"] == "refused"));
        assert_eq!(log[0]["detail"]["request"]["target"], "198.51.100.1");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn each_switch_of_the_configuration_holds() {
        let (dir, mut cfg) = desk("modes");
        cfg.modes.elevated = false;
        let why = ask(&cfg, &scan(|_, _| ())).unwrap_err();
        assert!(why.contains("`nmap`"), "{why}");
        assert!(why.contains("WEAPON_ELEVATED=1"), "{why}");
        ask(&cfg, &whois()).unwrap();
        cfg.modes.orchestrate = false;
        assert!(ask(&cfg, &whois()).unwrap_err().contains("orchestrate"));
        let mut cfg = desk("modes").1;
        cfg.engagement = PathBuf::new();
        let why = ask(&cfg, &scan(|_, _| ())).unwrap_err();
        assert!(why.contains("no engagement"), "{why}");
        // A mistake is no refusal.
        let before = log(&cfg).len();
        assert!(ask(&cfg, &scan(|a, _| a.tool = "x".into())).is_err());
        assert!(ask(&cfg, &scan(|a, _| a.target = "-oN".into())).is_err());
        let dig = Asked {
            tool: "dig".into(),
            ..whois()
        };
        assert_eq!(
            ask(&cfg, &dig).unwrap_err(),
            "`dig` is in no absolute folder of PATH; install it, or add its folder to PATH"
        );
        assert_eq!(log(&cfg).len(), before);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_run_starts_only_in_time_and_in_the_log() {
        let (dir, cfg) = desk("late");
        let cleared = ask(&cfg, &scan(|_, _| ())).unwrap();
        let why = cleared.begin(at("2030-01-01T23:59:30Z")).unwrap_err();
        assert!(why.contains("outlast"), "{why}");
        assert_eq!(log(&cfg)[0]["action"], "refused");
        // A folder cannot be written as a log.
        std::fs::remove_file(&cfg.audit_log).unwrap();
        std::fs::create_dir(&cfg.audit_log).unwrap();
        let why = ask(&cfg, &whois()).unwrap().begin(at(NOW)).unwrap_err();
        assert!(why.contains("not started"), "{why}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
