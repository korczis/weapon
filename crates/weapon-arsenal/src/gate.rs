//! The one way to run a program of the arsenal: [`clear`] judges, [`Cleared::begin`] logs and
//! gives the command line.
//!
//! Nothing here decides anew. An active program needs a [`Permit`] of the engagement the
//! configuration names, the same as `weapon scan`; its danger is asked of
//! [`Modes::permit`](weapon_core::Modes::permit) and running anything of `modes.orchestrate`. Modelled in
//! `lean/Weapon/Arsenal.lean`.

use std::ffi::OsString;

use chrono::{DateTime, TimeDelta, Utc};
use serde::{Serialize, Serializer};
use serde_json::json;
use weapon_core::audit::{Audit, Begun, Start};
use weapon_core::config::ELEVATE;
use weapon_core::engagement::{Action, Engagement, Permit, Planned};
use weapon_core::Config;

use crate::catalog::{get, none_excluded, Mode, Plan, Tool, Wrapped};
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
    /// What a local program works on. Only the command `arsenal local` hands it over, so nobody else
    /// reaches such a program.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub given: Option<Values>,
}

/// What the one at the command line gives a local program.
#[derive(Debug, Clone, Serialize)]
pub struct Values {
    /// Each with its name. The log of a refusal holds the names alone, because a value can hold a
    /// password.
    #[serde(serialize_with = "names")]
    pub values: Vec<(String, String)>,
    /// The run is stopped after this long, and never later than after [`LONGEST`].
    pub seconds: u64,
}

fn names<S: Serializer>(values: &[(String, String)], to: S) -> Result<S::Ok, S::Error> {
    to.collect_seq(values.iter().map(|(name, _)| name))
}

/// The longest a local program runs, in seconds. Nobody permits it a time, and a filter can loop.
pub const LONGEST: u64 = 60;
/// The most bytes it may write.
const LARGEST: u64 = 16 << 20;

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
    /// How many seconds a local program has.
    seconds: Option<u64>,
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
    /// The most bytes it may write.
    pub most: Option<u64>,
    pub audit: Audit,
    pub caller: String,
    /// Its line in the log, which waits for its end.
    pub begun: Begun,
}

/// Whether the configuration lets this program run.
fn allowed(cfg: &Config, tool: &Tool) -> Result<(), String> {
    cfg.may_run()?;
    let permitted = cfg.modes.permit(tool.id, tool.danger());
    permitted.map_err(|why| format!("{why}. {ELEVATE}"))
}

/// A local program has no target, no network and no permit: what it works on comes with the command.
fn local(cfg: &Config, tool: &Tool, asked: &Asked) -> Result<Plan, String> {
    allowed(cfg, tool)?;
    let given = asked.given.as_ref().ok_or_else(|| {
        format!(
            "`{0}` runs only from the command line of this machine: weapon arsenal local {0} NAME=VALUE",
            tool.id
        )
    })?;
    if !asked.target.is_empty() || asked.limits.is_some() {
        return Err(format!("`{}` takes no target and no limits", tool.id));
    }
    if !(1..=LONGEST).contains(&given.seconds) {
        return Err(format!("`{}` runs 1 to {LONGEST} seconds", tool.id));
    }
    let given: Vec<_> = given
        .values
        .iter()
        .map(|(name, value)| (&**name, &**value))
        .collect();
    Wrapped::plan(tool, None, &given, None)
}

fn judge(
    cfg: &Config,
    tool: &Tool,
    parts: Target,
    limits: Option<&Limits>,
    now: DateTime<Utc>,
) -> Result<(Plan, Option<Permit>), String> {
    allowed(cfg, tool)?;
    let limits = match (tool.mode, limits) {
        // `clear` asks no local one here, and its plan refuses a target.
        (Mode::Passive | Mode::Local, None) if matches!(&parts, Target::Ranges(r) if r.len() > 1) => {
            return Err(format!("`{}` takes one target", tool.id))
        }
        (Mode::Passive | Mode::Local, None) => return Ok((tool.plan(&parts, None)?, None)),
        (Mode::Passive | Mode::Local, Some(_)) => {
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
    let tool = get(&asked.tool)?;
    let judged = match tool.mode {
        Mode::Local => local(cfg, tool, asked).map(|plan| (plan, None)),
        _ if asked.given.is_some() => Err(format!(
            "`{}` takes a target: weapon arsenal run {0} TARGET",
            tool.id
        )),
        mode => {
            let target = Target::parts(&asked.target)?;
            // Only its host would be asked, and what stands behind it left out without a word.
            match mode {
                Mode::Active if asked.target.contains("://") => {
                    Err(format!("`{}` takes IPv4 addresses, not a URL", tool.id))
                }
                _ => judge(cfg, tool, target, asked.limits.as_ref(), now),
            }
        }
    };
    let (mut plan, permit) =
        judged.map_err(|why| audit.refuse("arsenal", caller, json!(asked), why))?;
    let mut env = passed(vars);
    plan.program = find(tool.program, &env)?;
    if tool.mode == Mode::Local {
        // A filter of jq can read every variable, and whoever wrote it may be somebody else.
        env.clear();
    }
    Ok(Cleared {
        plan,
        permit,
        seconds: asked.given.as_ref().map(|given| given.seconds),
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
        let seconds = permit.map(|p| p.action().seconds).or(self.seconds);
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
            most: self.seconds.map(|_| LARGEST),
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
        for program in ["nmap", "whois", "jq"] {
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
            given: None,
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
            given: None,
        }
    }

    fn jq(given: &[(&str, &str)]) -> Asked {
        let given = given.iter().map(|(n, v)| (n.to_string(), v.to_string()));
        Asked {
            tool: "jq".into(),
            target: String::new(),
            limits: None,
            given: Some(Values {
                values: given.collect(),
                seconds: LONGEST,
            }),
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

    /// One program of each mode is asked with the limits and values of the case, and then as a lookup asks
    /// it: without any.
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
            match case["in"]["mode"].as_str().unwrap() {
                "passive" => (asked.tool, asked.target) = (whois().tool, whois().target),
                "local" => (asked.tool, asked.target) = (jq(&[]).tool, String::new()),
                _ => {}
            }
            asked.limits = asked.limits.filter(|_| is("limits"));
            asked.given = jq(&[("filter", ".")]).given.filter(|_| is("given"));
            let starts = ask(&cfg, &asked).is_ok();
            (asked.limits, asked.given) = (None, None);
            let told = json!({ "starts": starts, "looked_up": ask(&cfg, &asked).is_ok() });
            assert_eq!(told, case["out"], "{case}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_local_program_runs_only_with_values_and_without_an_environment() {
        let (dir, mut cfg) = desk("local");
        // It needs no engagement and no elevated mode.
        (cfg.engagement, cfg.modes.elevated) = (PathBuf::new(), false);
        let run = ask(&cfg, &jq(&[("filter", ".a")])).unwrap();
        let run = run.begin(at(NOW)).unwrap();
        assert!(run.env.is_empty());
        assert_eq!(run.limit, Some((60, at("2030-01-01T00:01:00Z"))));
        assert_eq!(run.most, Some(16 << 20));
        let first = &log(&cfg)[0];
        assert_eq!(first["detail"]["seconds"], 60);
        let plan = &first["detail"]["plan"];
        assert!(plan["target"].is_null() && plan["input"] == "-", "{plan}");
        let program = dir.join("bin/jq").display().to_string();
        assert_eq!(plan["program"], program);

        let secret = [("filter", "-secret"), ("secret\n", "secret")];
        let as_others = Asked {
            given: None,
            target: "example.com".into(),
            ..jq(&[])
        };
        let with_target = Asked {
            target: "example.com".into(),
            ..jq(&[("filter", ".")])
        };
        let passive = Asked {
            given: jq(&[]).given,
            ..whois()
        };
        let timed = |seconds| {
            let mut asked = jq(&[("filter", ".")]);
            asked.given.as_mut().unwrap().seconds = seconds;
            asked
        };
        for (asked, wanted) in [
            (timed(0), "runs 1 to 60 seconds"),
            (timed(61), "runs 1 to 60 seconds"),
            (as_others, "only from the command line"),
            (with_target, "no target and no limits"),
            (passive, "takes a target"),
            (jq(&secret[..1]), "as `filter`"),
            (jq(&secret), r"no parameter `secret\n`"),
        ] {
            let why = ask(&cfg, &asked).unwrap_err();
            assert!(why.contains(wanted), "{why} / {wanted}");
            assert!(!why.contains("-secret"), "{why}");
        }
        let log = log(&cfg);
        assert_eq!(log.len(), 8);
        // The names of what was given, and no value.
        let request = &log[7]["detail"]["request"];
        assert_eq!(request["given"]["values"], json!(["filter", "secret\n"]));
        assert!(!log[6].to_string().contains("-secret"));
        cfg.modes.orchestrate = false;
        let why = ask(&cfg, &jq(&[("filter", ".")])).unwrap_err();
        assert!(why.contains("orchestrate"), "{why}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// `clear` asks no local program here. One that came all the same is not taken for a passive one.
    #[test]
    fn a_local_program_gets_no_target_by_the_way_of_the_others() {
        let (dir, cfg) = desk("astray");
        let jq = get("jq").unwrap();
        for (target, wanted) in [
            ("192.0.2.1,192.0.2.9", "takes one target"),
            ("192.0.2.1", "takes no target"),
        ] {
            let why = judge(&cfg, jq, Target::parts(target).unwrap(), None, at(NOW));
            let why = why.err().unwrap();
            assert!(why.contains(wanted), "{why} / {wanted}");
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
