//! The one way to run a program of the arsenal: [`clear`] judges, [`Cleared::begin`] logs and
//! gives the command line.
//!
//! Nothing here decides anew. An active program needs a [`Permit`] of the engagement the
//! configuration names, the same as `weapon scan`; its danger is asked of
//! [`Modes::permit`](weapon_core::Modes::permit) and running anything of `modes.orchestrate`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use weapon_core::audit::Audit;
use weapon_core::engagement::{Action, Engagement, Permit, Planned};
use weapon_core::Config;

use crate::catalog::{get, Mode, Plan, Tool};
use crate::target::Target;

/// One run, as it is asked for.
#[derive(Debug, Clone, Serialize)]
pub struct Asked {
    pub tool: String,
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
    hidden: Vec<String>,
    audit: Audit,
    caller: String,
}

/// A run that is in the log. Its end is logged when it is dropped.
#[derive(Debug)]
pub struct Run {
    pub plan: Plan,
    /// The variables its program must not get.
    pub hidden: Vec<String>,
    /// How long it may take.
    pub seconds: Option<u64>,
    /// How it ended.
    pub end: Value,
    audit: Audit,
    caller: String,
}

fn judge(
    cfg: &Config,
    tool: &Tool,
    target: &Target,
    limits: Option<&Limits>,
    now: DateTime<Utc>,
) -> Result<(Plan, Option<Permit>), String> {
    cfg.may_run()?;
    cfg.modes.permit(tool.id, tool.danger())?;
    let limits = match (tool.mode, limits) {
        (Mode::Passive, None) => return Ok((tool.plan(target, None)?, None)),
        (Mode::Passive, Some(_)) => {
            return Err(format!(
                "`{}` sends its target nothing and takes no limits",
                tool.id
            ))
        }
        (Mode::Active, None) => {
            return Err(format!("`{}` needs ports, a rate and seconds", tool.id))
        }
        (Mode::Active, Some(limits)) => limits,
    };
    // An engagement names addresses. Where a name leads is decided later, by somebody else.
    if matches!(target, Target::Name(_)) {
        return Err(format!("`{}` takes IPv4 addresses, not a name", tool.id));
    }
    // `U:53,80` means other ports to these programs than to an engagement.
    let known = |c: char| c.is_ascii_digit() || c == ',' || c == '-';
    if !limits.ports.chars().all(known) {
        return Err(format!(
            "`{}` takes TCP ports such as 80,8000-8099",
            tool.id
        ));
    }
    let action = Action {
        targets: vec![target.to_string()],
        exclude: limits.exclude.clone(),
        ports: limits.ports.clone(),
        rate: limits.rate,
        seconds: limits.seconds,
        offline: false,
    };
    let permit = Engagement::load(&cfg.engagement)?.permit(action, now)?;
    let plan = tool.plan(target, Some(permit.action()))?;
    permit.covers(&Planned {
        ranges: plan.networks.clone(),
        ports: permit.action().ports.clone(),
        rate: permit.action().rate as f64,
        transmits: true,
        fingerprint: String::new(),
    })?;
    Ok((plan, Some(permit)))
}

/// Judge one run. Nothing is started. What is turned down is logged; an unknown program and a
/// target that cannot be read are errors.
pub fn clear(
    cfg: &Config,
    audit: Audit,
    caller: &str,
    asked: &Asked,
    now: DateTime<Utc>,
) -> Result<Cleared, String> {
    let (tool, target) = (get(&asked.tool)?, Target::parse(&asked.target)?);
    let (plan, permit) = judge(cfg, tool, &target, asked.limits.as_ref(), now)
        .map_err(|why| audit.refuse("arsenal", caller, json!(asked), why))?;
    Ok(Cleared {
        plan,
        permit,
        hidden: cfg.secrets(),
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
        let detail = json!({
            "plan": self.plan,
            "engagement": permit.map(Permit::reference),
            "seconds": permit.map(|p| p.action().seconds),
        });
        self.audit
            .write("arsenal.run", &self.caller, detail)
            .map_err(|e| format!("not started, the audit log cannot be written: {e}"))?;
        Ok(Run {
            seconds: permit.map(|p| p.action().seconds),
            plan: self.plan,
            hidden: self.hidden,
            end: Value::Null,
            audit: self.audit,
            caller: self.caller,
        })
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        let detail = json!({ "tool": self.plan.tool, "target": self.plan.target, "end": self.end });
        self.audit.record("arsenal.end", &self.caller, detail);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        clear(cfg, Audit::new(&cfg.audit_log), "test", asked, at(NOW))
    }

    fn log(cfg: &Config) -> Vec<Value> {
        let text = std::fs::read_to_string(&cfg.audit_log).unwrap_or_default();
        let lines = text.lines().map(|l| serde_json::from_str(l).unwrap());
        lines.collect()
    }

    #[test]
    fn a_permitted_scan_is_logged_from_start_to_end() {
        let (dir, cfg) = desk("whole");
        let cleared = ask(&cfg, &scan(|_, _| ())).unwrap();
        // The engagement's own exclusion is left out as well.
        assert_eq!(cleared.plan().networks, ["192.0.2.0", "192.0.2.2/31"]);
        assert!(log(&cfg).is_empty());
        let mut run = cleared.begin(at(NOW)).unwrap();
        assert_eq!(run.seconds, Some(60));
        assert!(run.hidden.contains(&"WEAPON_LOCAL_TOKEN".to_string()));
        run.end = json!("done");
        drop(run);
        let log = log(&cfg);
        assert_eq!(log[0]["action"], "arsenal.run");
        assert_eq!(log[0]["detail"]["engagement"], "letter 7");
        assert_eq!(log[0]["detail"]["plan"]["argv"][4], "80");
        assert_eq!(log[1]["action"], "arsenal.end");
        assert_eq!(log[1]["detail"]["end"], "done");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_refusal_says_why_and_is_logged() {
        let (dir, cfg) = desk("refused");
        let cases = [
            (scan(|a, _| a.target = "198.51.100.1".into()), "outside"),
            (scan(|a, _| a.target = "192.0.0.0/16".into()), "outside"),
            (scan(|a, _| a.target = "192.0.2.1".into()), "is excluded"),
            (scan(|a, _| a.target = "example.com".into()), "not a name"),
            (scan(|_, l| l.ports = "22".into()), "not all within"),
            (scan(|_, l| l.ports = "U:53".into()), "takes TCP ports"),
            (scan(|_, l| l.ports = "80 -A".into()), "takes TCP ports"),
            (scan(|_, l| l.ports = String::new()), "not a port"),
            (scan(|_, l| l.rate = 101), "rate"),
            (scan(|_, l| l.rate = 0), "rate"),
            (scan(|_, l| l.seconds = 61), "deadline"),
            (scan(|_, l| l.exclude = vec!["x".into()]), "not a dotted"),
            (scan(|a, _| a.tool = "whois".into()), "takes no limits"),
            (
                Asked {
                    tool: "naabu".into(),
                    ..whois()
                },
                "needs ports",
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
        assert!(why.contains("modes.elevated"), "{why}");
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
        assert_eq!(log(&cfg).len(), before);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_run_starts_only_in_time_and_in_the_log() {
        let (dir, mut cfg) = desk("late");
        let cleared = ask(&cfg, &scan(|_, _| ())).unwrap();
        let why = cleared.begin(at("2030-01-01T23:59:30Z")).unwrap_err();
        assert!(why.contains("outlast"), "{why}");
        assert_eq!(log(&cfg)[0]["action"], "refused");
        // A folder cannot be written as a log.
        cfg.audit_log = dir.clone();
        let why = ask(&cfg, &whois()).unwrap().begin(at(NOW)).unwrap_err();
        assert!(why.contains("not started"), "{why}");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
