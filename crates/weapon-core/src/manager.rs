//! The management system that keeps a client's devices: its entry in the configuration, and what weapon asks of it.
//!
//! There is one kind, Microsoft Defender for Endpoint, with three measures: cut a device off, connect it again, and run the
//! one script that ends one process. Nothing else can be asked here, neither another script nor a command.
//!
//! Whether a request may have arrived is told apart from every refusal ([`Fault`]), because only the second may be tried again.

use std::io::Read;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use weapon_cases::measure::{Does, Keeps, Process, Stage, Wanted};

use crate::config::env_text;

/// The hosts of the interface that Microsoft names, and the one that gives a token. An address is no free setting, because
/// the secret of the application goes there.
const HOSTS: [&str; 8] = [
    "https://api.security.microsoft.com",
    "https://us.api.security.microsoft.com",
    "https://eu.api.security.microsoft.com",
    "https://uk.api.security.microsoft.com",
    "https://au.api.security.microsoft.com",
    "https://swa.api.security.microsoft.com",
    "https://ina.api.security.microsoft.com",
    "https://aea.api.security.microsoft.com",
];
const LOGIN: &str = "https://login.microsoftonline.com";
/// For whom the token is. The documentation still names the older host here.
const SCOPE: &str = "https://api.securitycenter.microsoft.com/.default";
/// Where the output of a script lies for half an hour.
const STORE: &str = ".core.windows.net";
const PATIENCE: Duration = Duration::from_secs(30);
const MOST: u64 = 4 << 20;
/// How many measures of one device are read at most, of the ten thousand that a page may hold.
const PAGE: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum System {
    Defender,
}

/// A `[[manager]]` of the configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manager {
    pub name: String,
    pub kind: System,
    /// The directory of the client and the application that it registered for weapon.
    pub tenant: String,
    pub client_id: String,
    /// The variable that holds the secret of that application.
    pub secret_env: String,
    /// The measures that the client permits at all. None without a word.
    #[serde(default)]
    pub allow: Vec<Does>,
    /// The name of the script in the library of the system that ends one process.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub script: String,
    /// The interface, one of those that Microsoft names, or a simulated one on this machine.
    #[serde(default = "first_host")]
    pub api: String,
}

fn first_host() -> String {
    HOSTS[0].into()
}

fn plain(text: &str) -> bool {
    let fits = |b: u8| b.is_ascii_alphanumeric() || b"._-".contains(&b);
    !text.is_empty() && text.bytes().all(fits)
}

/// Whether an address leads to a server on this machine, which stands for the system in a test.
fn simulated(address: &str) -> bool {
    let port = address.strip_prefix("http://127.0.0.1:");
    port.is_some_and(|port| port.parse::<u16>().is_ok())
}

impl Manager {
    pub(crate) fn fits(&self) -> Result<(), String> {
        let wrong = |why: &str| Err(format!("the manager `{}` {why}", self.name));
        if !weapon_verify::statement::is_name(&self.name) {
            return wrong("needs a `name` of letters, digits and . _ @ -");
        }
        // Both become a part of an address.
        if !plain(&self.tenant) || !plain(&self.client_id) {
            return wrong("needs the `tenant` and the `client_id` as they stand in the directory");
        }
        if self.secret_env.is_empty() {
            return wrong(
                "needs `secret_env`, the variable that holds the secret of the application",
            );
        }
        if !HOSTS.contains(&self.api.as_str()) && !simulated(&self.api) {
            return wrong("has an `api` that Microsoft does not name; the secret would go there");
        }
        if self.allow.contains(&Does::EndProcess) && !plain(&self.script) {
            return wrong("allows end_process, so it needs `script`, the name of the script in the library of the system");
        }
        Ok(())
    }

    /// How long an order has to be old before a system that holds nothing of it is believed.
    pub(crate) fn settles(&self) -> chrono::Duration {
        match self.is_simulated() {
            true => chrono::Duration::seconds(1),
            false => chrono::Duration::minutes(10),
        }
    }

    /// Where it is and whose. An order is asked about only where it was sent.
    pub(crate) fn address(&self) -> String {
        format!("{} {}", self.api, self.tenant)
    }

    /// What the system is asked for, as its path and body. None when the measure does not say all that it needs.
    fn asks(&self, wanted: &Wanted, mark: &str) -> Option<(&'static str, Value)> {
        let asked = match (wanted.does, wanted.keeps, &wanted.process) {
            (Does::Isolate, Some(keeps), _) => {
                let kind = match keeps {
                    Keeps::ManagementOnly => "Full",
                    Keeps::ChosenApps => "Selective",
                };
                let body = json!({ "Comment": mark, "IsolationType": kind });
                ("isolate", body)
            }
            (Does::Release, ..) => ("unisolate", json!({ "Comment": mark })),
            (Does::EndProcess, _, Some(process)) => {
                let params = json!([{ "key": "ScriptName", "value": self.script }, { "key": "Args", "value": told(process) }]);
                let run = json!([{ "type": "RunScript", "params": params }]);
                let body = json!({ "Comment": mark, "Commands": run });
                ("runliveresponse", body)
            }
            _ => return None,
        };
        Some(asked)
    }

    /// Where weapon gets its token.
    fn login(&self) -> &str {
        [LOGIN, &self.api][usize::from(self.is_simulated())]
    }

    /// Whether it is a server on this machine and no management system.
    pub fn is_simulated(&self) -> bool {
        simulated(&self.api)
    }
}

/// Why there is no answer that can be used.
#[derive(Debug, PartialEq)]
pub enum Fault {
    /// The system refused, or was never reached. Nothing came of it.
    Refused(String),
    /// The request may have arrived.
    Lost(String),
}

impl Fault {
    pub fn why(&self) -> &str {
        match self {
            Self::Refused(why) | Self::Lost(why) => why,
        }
    }
}

/// A device as the system names it.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    #[serde(rename = "computerDnsName", default)]
    pub name: String,
    #[serde(rename = "healthStatus", default)]
    pub health: String,
    #[serde(rename = "onboardingStatus", default)]
    pub onboarding: String,
    #[serde(rename = "lastSeen", default)]
    pub last_seen: String,
}

/// What the system says of one measure, with its whole answer.
#[derive(Debug, PartialEq)]
pub struct Said {
    pub id: String,
    pub stage: Stage,
    pub why: String,
    pub answer: Value,
}

/// One connection to the system, with the token it gave.
pub struct Session<'a> {
    cfg: &'a Manager,
    agent: ureq::Agent,
    token: String,
}

/// An answer, and whether the system took the request.
fn heard(sent: Result<ureq::Response, ureq::Error>) -> Result<Value, Fault> {
    let none = [ureq::ErrorKind::ConnectionFailed, ureq::ErrorKind::Dns];
    let response = match sent {
        Ok(response) => response,
        Err(ureq::Error::Status(code, response)) => {
            let told = body(response).unwrap_or_default();
            let word = told["error"]["code"].as_str().or(told["error"].as_str());
            let why = format!("the system answered {code} {}", word.unwrap_or(""));
            // A server that fails may have done it before.
            return Err(match code {
                400..=499 if code != 408 => Fault::Refused(why.trim_end().into()),
                _ => Fault::Lost(why.trim_end().into()),
            });
        }
        // The address of the result holds a signature, so no error repeats an address.
        Err(ureq::Error::Transport(e)) if none.contains(&e.kind()) => {
            return Err(Fault::Refused(format!(
                "the system was not reached: {}",
                e.kind()
            )))
        }
        Err(ureq::Error::Transport(e)) => {
            return Err(Fault::Lost(format!("no answer: {}", e.kind())))
        }
    };
    body(response).ok_or_else(|| Fault::Lost("the answer cannot be read".into()))
}

fn body(response: ureq::Response) -> Option<Value> {
    let mut text = Vec::new();
    let mut all = response.into_reader().take(MOST + 1);
    all.read_to_end(&mut text).ok()?;
    (text.len() as u64 <= MOST)
        .then(|| serde_json::from_slice(&text).ok())
        .flatten()
}

/// Whether the output of a script may lie here: in the store of Microsoft, whatever the account is called.
fn is_store(link: &str) -> bool {
    let host = link
        .strip_prefix("https://")
        .and_then(|l| l.split('/').next());
    let fits = |b: u8| b.is_ascii_alphanumeric() || b".-".contains(&b);
    host.is_some_and(|h| h.ends_with(STORE) && h.bytes().all(fits))
}

/// Whether the system calls a device by this: 40 digits of 0-9 and a-f. It would also take a name, which two may have.
fn is_device(id: &str) -> bool {
    id.len() == 40 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// What the one script is told. It compares all three again on the device, right before it ends the process.
fn told(process: &Process) -> String {
    format!("{} {} {}", process.pid, process.started, process.sha256)
}

/// What the script said, read strictly: what it does not say in these words is not known.
fn ended(output: &Value) -> (Stage, String) {
    let text = output["script_output"].as_str().unwrap_or_default().trim();
    let last = text.lines().last().unwrap_or_default();
    let word: Option<Value> = serde_json::from_str(last).ok();
    let word = word.as_ref().and_then(|w| w["weapon"].as_str());
    let (stage, why) = match (word, output["exit_code"].as_i64()) {
        (Some("ended"), Some(0)) => (
            Stage::Confirmed,
            "the script compared the process, ended it and saw it gone",
        ),
        (Some("gone"), Some(_)) => (
            Stage::Failed,
            "no process had that number any more, and nothing was ended",
        ),
        (Some("another"), Some(_)) => (
            Stage::Failed,
            "the process with that number is another one, and nothing was ended",
        ),
        (Some("refused"), Some(_)) => (
            Stage::Failed,
            "the device did not let the script end the process",
        ),
        (Some("unseen"), Some(_)) => (
            Stage::NotKnown,
            "the script asked for the end of the process and did not see it",
        ),
        _ => (
            Stage::NotKnown,
            "the script gave no answer that weapon knows",
        ),
    };
    (stage, why.into())
}

impl<'a> Session<'a> {
    pub fn open(cfg: &'a Manager) -> Result<Self, Fault> {
        let secret = env_text(&cfg.secret_env).map_err(Fault::Refused)?;
        let unset = || Fault::Refused(format!("{} is not set", cfg.secret_env));
        let secret = secret.filter(|s| !s.is_empty()).ok_or_else(unset)?;
        // A redirect would carry the token elsewhere.
        let agent = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(PATIENCE)
            .build();
        let login = cfg.login();
        let form = [
            ("grant_type", "client_credentials"),
            ("client_id", &cfg.client_id),
            ("client_secret", &secret),
            ("scope", SCOPE),
        ];
        let url = format!("{login}/{}/oauth2/v2.0/token", cfg.tenant);
        // Nothing was asked for yet, so nothing can have happened.
        let given = heard(agent.post(&url).send_form(&form));
        let given = given.map_err(|f| Fault::Refused(format!("no token: {}", f.why())))?;
        let token = given["access_token"].as_str().map(String::from);
        let token =
            token.ok_or_else(|| Fault::Refused("no token: the answer holds none".into()))?;
        Ok(Self { cfg, agent, token })
    }

    fn url(&self, path: &str) -> String {
        format!("{}/api/{path}", self.cfg.api)
    }

    fn get(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, Fault> {
        let mut asked = self.agent.get(&self.url(path));
        for (name, value) in query {
            asked = asked.query(name, value);
        }
        heard(
            asked
                .set("Authorization", &format!("Bearer {}", self.token))
                .call(),
        )
    }

    /// The one device that carries this id and this name.
    pub fn device(&self, wanted: &Wanted) -> Result<Device, Fault> {
        let no = |why: String| Fault::Refused(why);
        if !is_device(&wanted.device) {
            return Err(no("`device` is the id of the device in the system, 40 digits of 0-9 and a-f, and not its name".into()));
        }
        let found = self.get(&format!("machines/{}", wanted.device), &[])?;
        let found: Device = serde_json::from_value(found)
            .map_err(|_| no("the system names no device in its answer".into()))?;
        if found.id != wanted.device {
            return Err(no("the system answered with another device".into()));
        }
        if !found.name.eq_ignore_ascii_case(&wanted.device_name) {
            return Err(no(format!(
                "the device carries the name `{}` there, and `{}` was permitted",
                found.name, wanted.device_name
            )));
        }
        if !found.onboarding.eq_ignore_ascii_case("onboarded") {
            return Err(no("the system does not manage this device".into()));
        }
        // A cut waits for a device up to three days. A process is another one by then.
        if wanted.process.is_some() && found.health != "Active" {
            return Err(no(format!(
                "the device is {}, so nobody can say what runs there now",
                found.health
            )));
        }
        Ok(found)
    }

    /// The measures of a device, the newest of them or all, and whether these are all.
    fn all(&self, device: &str) -> Result<(Vec<Value>, bool), Fault> {
        let filter = format!("machineId eq '{device}'");
        let page = PAGE.to_string();
        let all = self.get("machineactions", &[("$filter", &filter), ("$top", &page)])?;
        let unread = || Fault::Lost("the list of measures cannot be read".into());
        let found = all["value"].as_array().cloned().ok_or_else(unread)?;
        let whole = found.len() < PAGE && all.get("@odata.nextLink").is_none();
        Ok((found, whole))
    }

    /// Whether the system still works on a measure of this device that weapon did not send for this action.
    pub fn busy(&self, device: &str) -> Result<Option<String>, Fault> {
        let (all, whole) = self.all(device)?;
        if !whole {
            return Err(Fault::Refused(
                "the device has more measures than weapon reads".into(),
            ));
        }
        let open = all
            .iter()
            .find(|a| matches!(a["status"].as_str(), Some("Pending" | "InProgress")));
        Ok(open.map(|a| {
            format!(
                "{} {}",
                a["type"].as_str().unwrap_or("?"),
                a["id"].as_str().unwrap_or("?")
            )
        }))
    }

    /// Send a measure. `mark` stands in its comment, by which it is found again.
    pub fn start(&self, wanted: &Wanted, mark: &str) -> Result<Said, Fault> {
        let unsaid = || Fault::Refused("the measure does not say all that it needs".into());
        let (path, body) = self.cfg.asks(wanted, mark).ok_or_else(unsaid)?;
        let url = self.url(&format!("machines/{}/{path}", wanted.device));
        let asked = self
            .agent
            .post(&url)
            .set("Authorization", &format!("Bearer {}", self.token));
        let mut said = self.read(wanted, heard(asked.send_json(body))?)?;
        if said.stage != Stage::NotKnown {
            // Whether it is done is a question of its own, for a script with what it printed.
            (said.stage, said.why) = (
                Stage::Accepted,
                "the system took it over; ask for its state".into(),
            );
        }
        Ok(said)
    }

    /// What became of a measure that the system gave this id.
    pub fn state(&self, wanted: &Wanted, id: &str) -> Result<Said, Fault> {
        let odd = || Fault::Refused("that is no id of a measure".into());
        let id = Some(id).filter(|id| plain(id)).ok_or_else(odd)?;
        let mut said = self.read(wanted, self.get(&format!("machineactions/{id}"), &[])?)?;
        if wanted.does != Does::EndProcess {
            return Ok(said);
        }
        // The script may have ended the process before the system failed or somebody cancelled it.
        let output = match said.stage {
            Stage::Confirmed => self.output(id)?,
            Stage::Failed => self.output(id).unwrap_or_default(),
            _ => return Ok(said),
        };
        (said.stage, said.why) = ended(&output);
        said.answer = json!({ "action": said.answer, "output": output });
        Ok(said)
    }

    /// The measure that carries the mark. None, and whether the whole list was seen.
    pub fn find(&self, wanted: &Wanted, mark: &str) -> Result<(Option<Said>, bool), Fault> {
        let (all, whole) = self.all(&wanted.device)?;
        let own = |a: &Value| {
            a["requestorComment"]
                .as_str()
                .is_some_and(|c| c.contains(mark))
        };
        let mut own = all.into_iter().filter(own);
        match (own.next(), own.next()) {
            (Some(_), Some(_)) => Err(Fault::Lost(
                "more than one measure there carries the mark of this order".into(),
            )),
            (Some(one), None) => {
                let id = one["id"].as_str().unwrap_or_default().to_string();
                self.state(wanted, &id).map(|said| (Some(said), whole))
            }
            _ => Ok((None, whole)),
        }
    }

    fn read(&self, wanted: &Wanted, answer: Value) -> Result<Said, Fault> {
        let text = |name: &str| answer[name].as_str().unwrap_or_default();
        let kind = match wanted.does {
            Does::Isolate => "Isolate",
            Does::Release => "Unisolate",
            Does::EndProcess => "LiveResponse",
        };
        if text("id").is_empty() || text("machineId") != wanted.device || text("type") != kind {
            return Err(Fault::Lost(
                "the system answered about another measure".into(),
            ));
        }
        let (stage, why) = match text("status") {
            "Pending" => (
                Stage::Accepted,
                "the system took it over, and the device did not yet",
            ),
            "InProgress" => (
                Stage::Accepted,
                "the system says that the device works on it",
            ),
            "Succeeded" => (Stage::Confirmed, "the system says that it was done"),
            "Failed" => (Stage::Failed, "the system says that it failed"),
            "Cancelled" => (Stage::Failed, "it was cancelled in the system"),
            // The system gave up waiting. What the device did, it does not say.
            "TimeOut" => (
                Stage::NotKnown,
                "the system waited too long and does not know",
            ),
            _ => (
                Stage::NotKnown,
                "the system names a state that weapon does not know",
            ),
        };
        Ok(Said {
            id: text("id").into(),
            stage,
            why: why.into(),
            answer,
        })
    }

    /// The output of the script. Its address holds its own right, so the token does not go along.
    fn output(&self, id: &str) -> Result<Value, Fault> {
        let path = format!("machineactions/{id}/GetLiveResponseResultDownloadLink(index=0)");
        let link = self.get(&path, &[])?;
        let link = link["value"].as_str().unwrap_or_default();
        let own = is_store(link);
        let here = self.cfg.is_simulated() && link.starts_with(&format!("{}/", self.cfg.api));
        if !own && !here {
            return Err(Fault::Lost(
                "the output of the script lies where weapon does not fetch it".into(),
            ));
        }
        heard(self.agent.get(link).call())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system(api: &str) -> Manager {
        let all = serde_json::json!({ "name": "edr", "kind": "defender", "tenant": "t", "client_id": "c", "secret_env": "S", "api": api });
        serde_json::from_value(all).unwrap()
    }

    #[test]
    fn a_simulated_system_stands_apart_from_a_real_one() {
        let (real, here) = (system(HOSTS[0]), system("http://127.0.0.1:1"));
        assert_eq!((real.login(), real.settles().num_minutes()), (LOGIN, 10));
        assert_eq!(
            (here.login(), here.settles().num_seconds()),
            (here.api.as_str(), 1)
        );
        assert!(real.address() != here.address());
    }

    #[test]
    fn the_output_is_fetched_from_the_store_and_nowhere_else() {
        assert!(is_store(&format!("https://account{STORE}/a?sig=1")));
        for link in [
            "",
            "https://example.com/a",
            &format!("http://account{STORE}/a"),
            &format!("https://u@account{STORE}/a"),
        ] {
            assert!(!is_store(link), "{link}");
        }
    }

    /// Nothing is asked of a system for what is not said whole.
    #[test]
    fn what_does_not_say_all_is_not_sent() {
        let cfg = system("http://127.0.0.1:1");
        let session = Session {
            cfg: &cfg,
            agent: ureq::agent(),
            token: "T".into(),
        };
        let wanted = serde_json::json!({ "does": "isolate", "system": "edr", "device": "d", "device_name": "n", "before": "collected_first", "touches": "x" });
        let wanted: Wanted = serde_json::from_value(wanted).unwrap();
        let whole = |more: &[(&str, &str)]| {
            let mut all = serde_json::to_value(&wanted).unwrap();
            for (name, value) in more {
                all[name] = value.to_string().into();
            }
            serde_json::from_value::<Wanted>(all).unwrap()
        };
        for (keeps, kind) in [("management_only", "Full"), ("chosen_apps", "Selective")] {
            let (path, body) = cfg.asks(&whole(&[("keeps", keeps)]), "m").unwrap();
            assert_eq!((path, &body["IsolationType"]), ("isolate", &json!(kind)));
        }
        let (path, body) = cfg.asks(&whole(&[("does", "release")]), "m").unwrap();
        assert_eq!((path, body), ("unisolate", json!({ "Comment": "m" })));
        let mut end = serde_json::to_value(whole(&[("does", "end_process")])).unwrap();
        end["process"] =
            json!({ "pid": 7, "started": "2027-01-01T10:00:00.123Z", "sha256": "a".repeat(64) });
        let (path, body) = cfg
            .asks(&serde_json::from_value(end).unwrap(), "m")
            .unwrap();
        assert_eq!(
            (path, &body["Commands"][0]["type"]),
            ("runliveresponse", &json!("RunScript"))
        );
        let lacks = session.start(&wanted, "mark").unwrap_err();
        assert!(lacks.why().contains("does not say all"));
        let odd = session.state(&wanted, "../machines").unwrap_err();
        assert!(odd.why().contains("no id of a measure"));
        // Nobody listens there, so nothing can have happened.
        let away = session.state(&wanted, "a-1").unwrap_err();
        assert!(matches!(&away, Fault::Refused(why) if why.contains("was not reached")));
    }
}
