//! A measure on a managed device from its proposal to what the system confirmed, through the real program and against a
//! simulated management system. The answers have the form that Microsoft documents for Defender for Endpoint; no real
//! system, device or person is in them.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

const DEVICE: &str = "1e5bc9d7e413ddd7902c2932e418702b84d0cc07";
const ANN: &str = "ann-ann-ann-ann-ann-ann-ann-ann-ann";
const BEN: &str = "ben-ben-ben-ben-ben-ben-ben-ben-ben";
const NOBODY: &str = "";
const SECRET: &str = "a-constructed-secret";

/// What the simulated system does, and what it was asked.
struct World {
    /// How it answers the next measure: `take`, `lose` (it takes it and says nothing), `drop` (it never gets it),
    /// `refuse`, `break` (it takes it and fails) or `odd`.
    how: &'static str,
    /// The state of each measure, and what the script printed.
    status: &'static str,
    output: Value,
    device: Value,
    /// Where the output of a script lies.
    link: Option<&'static str>,
    actions: Vec<Value>,
    started: Vec<(String, Value)>,
    /// Says that there are more measures than it lists.
    more: bool,
    /// What nobody may write into from the moment the measure arrives.
    shut: Option<PathBuf>,
    /// What stands in the answers to addresses that hold this part, instead of what belongs there.
    instead: Option<(&'static str, &'static str)>,
    /// Whether the address of an output was asked with the token.
    leaked: bool,
}

fn allow(path: &std::path::Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

struct Simulated {
    url: String,
    world: Arc<Mutex<World>>,
}

fn answer(
    world: &mut World,
    url: &str,
    line: &str,
    token: bool,
    body: &str,
) -> Option<(u16, Value)> {
    let (method, path) = line.split_once(' ').unwrap();
    let path = path.split(' ').next().unwrap();
    if path.ends_with("/oauth2/v2.0/token") {
        let whole = body.contains("grant_type=client_credentials") && body.contains(SECRET);
        return Some(match whole {
            true => (
                200,
                json!({ "token_type": "Bearer", "expires_in": 3599, "access_token": "T" }),
            ),
            false => (401, json!({ "error": "invalid_client" })),
        });
    }
    if path == "/output" {
        world.leaked |= token;
        return Some((200, world.output.clone()));
    }
    assert!(token, "{path} was asked without the token");
    if let Some(rest) = path.strip_prefix("/api/machines/") {
        if method == "GET" {
            return Some(match rest == DEVICE {
                true => (200, world.device.clone()),
                false => (404, json!({ "error": { "code": "ResourceNotFound" } })),
            });
        }
        let does = rest.split_once('/').unwrap().1;
        let body: Value = serde_json::from_str(body).unwrap();
        world.started.push((does.into(), body.clone()));
        if let Some(shut) = &world.shut {
            allow(shut, 0o500);
        }
        match world.how {
            "drop" => return None,
            "refuse" => {
                return Some((
                    400,
                    json!({ "error": { "code": "ActiveRequestAlreadyExists" } }),
                ))
            }
            _ => {}
        }
        let kind = match does {
            "isolate" => "Isolate",
            "unisolate" => "Unisolate",
            _ => "LiveResponse",
        };
        let id = format!("a-{}", world.actions.len() + 1);
        let action = json!({ "id": id, "type": kind, "requestorComment": body["Comment"], "status": "Pending", "machineId": DEVICE,
            "computerDnsName": "desk-1.example.com", "creationDateTimeUtc": "2027-01-02T10:00:00Z" });
        world.actions.push(action.clone());
        return match world.how {
            "lose" => None,
            "break" => Some((503, json!({}))),
            "odd" => Some((
                201,
                json!({ "id": id, "type": "RunAntiVirusScan", "machineId": DEVICE, "status": "Pending" }),
            )),
            _ => Some((201, action)),
        };
    }
    let rest = path.strip_prefix("/api/machineactions").unwrap();
    if rest.starts_with('?') {
        assert!(rest.contains(DEVICE), "{rest}");
        let mut all = json!({ "value": world.actions });
        if world.more {
            all["@odata.nextLink"] = json!("more");
        }
        return Some((200, all));
    }
    let (id, more) = rest[1..].split_once('/').unwrap_or((&rest[1..], ""));
    let found = world.actions.iter().find(|a| a["id"] == id);
    let Some(found) = found else {
        return Some((404, json!({ "error": { "code": "ResourceNotFound" } })));
    };
    if more.starts_with("GetLiveResponseResultDownloadLink") {
        let link = world.link.map_or(format!("{url}/output"), String::from);
        return Some((200, json!({ "value": link })));
    }
    let mut found = found.clone();
    found["status"] = json!(world.status);
    Some((200, found))
}

fn serve(stream: TcpStream, url: &str, world: &Mutex<World>) {
    let mut reader = BufReader::new(stream);
    let (mut line, mut length, mut token) = (String::new(), 0, false);
    reader.read_line(&mut line).unwrap();
    loop {
        let mut head = String::new();
        if reader.read_line(&mut head).unwrap_or(0) == 0 || head.trim().is_empty() {
            break;
        }
        let head = head.to_ascii_lowercase();
        if let Some(n) = head.strip_prefix("content-length:") {
            length = n.trim().parse().unwrap();
        }
        token |= head.trim() == "authorization: bearer t";
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let body = String::from_utf8(body).unwrap();
    let mut world = world.lock().unwrap();
    let instead = world.instead.filter(|(part, _)| line.contains(part));
    let told = match instead {
        Some((_, text)) => Some((200, text.to_string())),
        None => answer(&mut world, url, line.trim(), token, &body)
            .map(|(code, told)| (code, told.to_string())),
    };
    drop(world);
    if let Some((code, told)) = told {
        let head =
            format!("HTTP/1.1 {code} X\r\ncontent-type: application/json\r\nconnection: close");
        let whole = format!("{head}\r\ncontent-length: {}\r\n\r\n{told}", told.len());
        let _ = reader.into_inner().write_all(whole.as_bytes());
    }
}

impl Simulated {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let device = json!({ "id": DEVICE, "computerDnsName": "desk-1.example.com", "healthStatus": "Active",
            "onboardingStatus": "onboarded", "lastSeen": "2027-01-02T09:00:00Z", "osPlatform": "Windows11" });
        let world = Arc::new(Mutex::new(World {
            how: "take",
            status: "Succeeded",
            output: json!({}),
            device,
            link: None,
            actions: Vec::new(),
            started: Vec::new(),
            more: false,
            shut: None,
            instead: None,
            leaked: false,
        }));
        let (kept, own) = (world.clone(), url.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                serve(stream.unwrap(), &own, &kept);
            }
        });
        Self { url, world }
    }

    fn set(&self, change: impl FnOnce(&mut World)) {
        change(&mut self.world.lock().unwrap());
    }

    fn started(&self) -> usize {
        self.world.lock().unwrap().started.len()
    }
}

struct Place {
    dir: PathBuf,
    system: Simulated,
    id: String,
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn place(name: &str) -> Place {
    let dir = std::env::temp_dir().join(format!("weapon-measured-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let system = Simulated::new();
    let config = format!(
        "audit_log = 'audit.jsonl'\nbind = '{}'\nlocal_token = 'local'\n[modes]\nintrospect = true\norchestrate = true\n\
         [[principal]]\nid = 'ann'\nkind = 'person'\ntoken_env = 'TOKEN_OF_ANN'\n\
         [[principal]]\nid = 'ben'\nkind = 'person'\ntoken_env = 'TOKEN_OF_BEN'\n\
         [[manager]]\nname = 'edr'\nkind = 'defender'\ntenant = 'a-tenant'\nclient_id = 'an-application'\n\
         secret_env = 'EDR_SECRET'\nallow = ['isolate', 'release', 'end_process']\nscript = 'weapon-end-process.ps1'\napi = '{}'\n\
         [[manager]]\nname = 'other'\nkind = 'defender'\ntenant = 'a'\nclient_id = 'b'\nsecret_env = 'NOT_SET'\nallow = ['release']\napi = '{}'\n\
         [[manager]]\nname = 'away'\nkind = 'defender'\ntenant = 'a'\nclient_id = 'b'\nsecret_env = 'EDR_SECRET'\nallow = ['release']\napi = 'http://127.0.0.1:1'\n",
        common::ANY, system.url, system.url
    );
    std::fs::write(dir.join("weapon.toml"), config).unwrap();
    let mut place = Place {
        dir,
        system,
        id: String::new(),
    };
    let opened = place.case(
        ANN,
        &[
            "open",
            "Constructed",
            "--question",
            "Is it safe?",
            "--client",
            "Nobody",
            "--synthetic",
        ],
    );
    place.id = opened.unwrap()["case"].as_str().unwrap().into();
    place
}

const CUT: &[&str] = &["measure=isolate", "keeps=management_only"];

impl Place {
    fn command(&self, own: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
        command.arg("--config").arg(self.dir.join("weapon.toml"));
        command.arg("--root").arg(&self.dir).current_dir(&self.dir);
        command.env("WEAPON_TOKEN", own).env("EDR_SECRET", SECRET);
        command.env("TOKEN_OF_ANN", ANN).env("TOKEN_OF_BEN", BEN);
        command.env_remove("NOT_SET").stdin(Stdio::null());
        command
    }

    fn case(&self, own: &str, words: &[&str]) -> Result<Value, String> {
        let out = self.command(own).arg("case").args(words).output().unwrap();
        match out.status.success() {
            true => Ok(serde_json::from_slice(&out.stdout).unwrap()),
            false => Err(String::from_utf8(out.stderr).unwrap()),
        }
    }

    /// An action that ann proposed and ben authorized.
    fn authorized(&self, facts: &[&str]) -> String {
        let device = format!("device={DEVICE}");
        let all = [
            "owner=the client",
            "system=edr",
            &device,
            "device_name=desk-1.example.com",
            "before=collected_first",
            "touches=open connections",
        ];
        let mut words = vec!["state", &self.id, "action", "A measure", "--by", "ann"];
        // A later one counts.
        for fact in all.iter().chain(facts) {
            words.extend(["--fact", fact]);
        }
        let item = self.case(ANN, &words).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        for (own, to) in [(ANN, "reviewed"), (BEN, "authorized")] {
            self.case(
                own,
                &["review", &self.id, &item, to, "--by", "x", "--why", "y"],
            )
            .unwrap();
        }
        item
    }

    fn measure(&self, own: &str, item: &str) -> Result<Value, String> {
        self.case(
            own,
            &[
                "measure",
                &self.id,
                item,
                "--device",
                "desk-1.example.com",
                "--by",
                "ann",
                "--why",
                "it still sends",
            ],
        )
    }

    fn state(&self, order: &str) -> Result<Value, String> {
        self.case("", &["measure-state", &self.id, order])
    }

    fn refused(&self, item: &str) -> String {
        let before = self.system.started();
        let why = self.measure(ANN, item).unwrap_err();
        assert_eq!(self.system.started(), before, "something was sent: {why}");
        why
    }

    fn process(&self) -> String {
        let hash = format!("sha256={}", "a".repeat(64));
        self.authorized(&[
            "measure=end_process",
            "pid=4242",
            "started=2027-01-02T08:00:00.123Z",
            &hash,
        ])
    }
}

#[test]
fn a_device_is_cut_off_confirmed_and_connected_again() {
    let place = place("whole");
    let cut = place.authorized(CUT);
    let told = place.measure(ANN, &cut).unwrap();
    assert_eq!(
        (&told["id"], &told["stage"], &told["simulated"]),
        (&json!("o1"), &json!("accepted"), &json!(true))
    );
    assert_eq!(told["device"]["healthStatus"], "Active");
    {
        let world = place.system.world.lock().unwrap();
        let (does, body) = &world.started[0];
        assert_eq!(
            (does.as_str(), &body["IsolationType"]),
            ("isolate", &json!("Full"))
        );
        let comment = body["Comment"].as_str().unwrap();
        assert!(
            comment.contains(&place.id) && !comment.contains("still sends"),
            "{comment}"
        );
    }
    // Accepted is not done, and the same is not sent twice.
    assert!(place.refused(&cut).contains("accepted, not confirmed"));
    place.system.set(|w| w.status = "InProgress");
    let on = place.state("o1").unwrap();
    assert_eq!(on["stage"], "accepted");
    place.system.set(|w| w.status = "Succeeded");
    let done = place.state("o1").unwrap();
    assert_eq!(done["stage"], "confirmed");
    // What is confirmed needs no further question, and a person says with that answer that it was carried out.
    place.system.set(|w| w.status = "Failed");
    assert_eq!(place.state("o1").unwrap()["stage"], "confirmed");
    let shown = done["answer"].as_str().unwrap();
    place
        .case(
            BEN,
            &[
                "review",
                &place.id,
                &cut,
                "performed",
                "--by",
                "ben",
                "--why",
                "the system says so",
                "--supports",
                shown,
            ],
        )
        .unwrap();
    assert!(place.refused(&cut).contains("is performed"));

    place.system.set(|w| w.status = "Succeeded");
    let chosen = place.authorized(&["measure=isolate", "keeps=chosen_apps"]);
    place.system.set(|w| w.actions.clear());
    place.measure(ANN, &chosen).unwrap();
    let back = place.authorized(&["measure=release"]);
    // The system still works on the other one.
    assert!(place
        .refused(&back)
        .contains("still works on `Isolate a-1`"));
    place.system.set(|w| w.actions.clear());
    place.measure(ANN, &back).unwrap();
    {
        let world = place.system.world.lock().unwrap();
        assert_eq!(world.started[1].1["IsolationType"], "Selective");
        assert_eq!(world.started[2].0, "unisolate");
    }
    let report = place
        .case("", &["report", &place.id, "--language", "cs"])
        .unwrap();
    let text = report["text"].as_str().unwrap();
    assert!(
        text.contains("odesláno systému jako o1, `edr`, simulovaný")
            && text.contains("token patří `ann`")
            && text.contains("simulovaný")
            && text.contains("přijato, nepotvrzeno")
            && text.contains("potvrzeno systémem"),
        "{text}"
    );
    assert!(text.contains("a simulated system"), "{text}");
    let log = std::fs::read_to_string(place.dir.join("audit.jsonl")).unwrap();
    assert!(!log.contains(SECRET) && log.contains("\"measure\""));
}

#[test]
fn a_lost_answer_is_not_known_and_is_looked_for() {
    let place = place("lost");
    let cut = place.authorized(CUT);
    for (how, order) in [("lose", "o1"), ("break", "o2"), ("odd", "o3")] {
        place.system.set(|w| {
            w.how = how;
            w.actions.clear();
        });
        let told = place.measure(ANN, &cut).unwrap();
        assert_eq!(
            (&told["id"], &told["stage"]),
            (&json!(order), &json!("not_known")),
            "{how}"
        );
        assert!(place.refused(&cut).contains("not known; ask the system"));
        // It carries the mark there, so it is found. Then it failed, and may be sent again.
        place.system.set(|w| w.status = "Failed");
        assert_eq!(place.state(order).unwrap()["stage"], "failed");
    }
    // One that never arrived: not believed at once, and certain when the system still has nothing later.
    place.system.set(|w| {
        w.how = "drop";
        w.actions.clear();
    });
    assert_eq!(place.measure(ANN, &cut).unwrap()["stage"], "not_known");
    let mut told = place.state("o4").unwrap();
    while told["stage"] == "not_known" {
        assert!(
            told["why"].as_str().unwrap().contains("ask again"),
            "{told}"
        );
        std::thread::sleep(std::time::Duration::from_millis(200));
        told = place.state("o4").unwrap();
    }
    assert_eq!(told["stage"], "absent");
    // The system gave up waiting: that is no failure.
    place.system.set(|w| {
        w.how = "take";
        w.status = "TimeOut";
    });
    place.measure(ANN, &cut).unwrap();
    for _ in 0..2 {
        assert_eq!(place.state("o5").unwrap()["stage"], "not_known");
    }
    assert!(place.refused(&cut).contains("not known"));
    let orders = place.case("", &["show", &place.id, "orders"]).unwrap();
    assert_eq!(
        orders["shown"][4]["told"].as_array().unwrap().len(),
        2,
        "the same is kept once"
    );
}

#[test]
fn one_process_is_ended_and_no_other() {
    let place = place("process");
    let one = place.process();
    place
        .system
        .set(|w| w.device["healthStatus"] = json!("Inactive"));
    assert!(place.refused(&one).contains("the device is Inactive"));
    place
        .system
        .set(|w| w.device["healthStatus"] = json!("Active"));
    let said = |word: &str, code: u8| json!({ "script_name": "s", "exit_code": code, "script_output": format!("Transcript\r\n{{\"weapon\":\"{word}\"}}\r\n"), "script_errors": "" });
    for (n, (word, code, stage)) in [
        ("another", 3, "failed"),
        ("gone", 3, "failed"),
        ("refused", 3, "failed"),
        ("ended", 0, "confirmed"),
    ]
    .into_iter()
    .enumerate()
    {
        place.system.set(|w| {
            w.output = said(word, code);
            w.actions.clear();
        });
        let order = place.measure(ANN, &one).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(order, format!("o{}", n + 1));
        assert_eq!(place.state(&order).unwrap()["stage"], stage, "{word}");
    }
    let world = place.system.world.lock().unwrap();
    assert!(!world.leaked, "the token went to where the output lies");
    let run = &world.started[0].1["Commands"][0];
    assert_eq!(
        (&run["type"], &run["params"][0]["value"]),
        (&json!("RunScript"), &json!("weapon-end-process.ps1"))
    );
    let args = format!("4242 2027-01-02T08:00:00.123Z {}", "a".repeat(64));
    assert_eq!(run["params"][1]["value"], args);
}

#[test]
fn an_output_that_nobody_can_read_is_not_known() {
    let place = place("output");
    let one = place.process();
    place.measure(ANN, &one).unwrap();
    place.system.set(|w| w.status = "InProgress");
    assert_eq!(place.state("o1").unwrap()["stage"], "accepted");
    place.system.set(|w| {
        w.status = "Succeeded";
        w.link = Some("http://elsewhere.example.com/x");
    });
    assert!(place.state("o1").unwrap_err().contains("does not fetch it"));
    place.system.set(|w| w.link = None);
    // It failed or was cancelled there, and the script had run before.
    for status in ["Failed", "Cancelled"] {
        place.system.set(|w| w.status = status);
        assert_eq!(place.state("o1").unwrap()["stage"], "not_known", "{status}");
    }
    place.system.set(|w| {
        w.status = "Succeeded";
        w.output = json!({ "exit_code": 4, "script_output": "{\"weapon\":\"unseen\"}" });
    });
    let told = place.state("o1").unwrap();
    assert!(
        told["why"].as_str().unwrap().contains("did not see it"),
        "{told}"
    );
    place
        .system
        .set(|w| w.output = json!({ "exit_code": 1, "script_output": "ended" }));
    let told = place.state("o1").unwrap();
    assert_eq!(told["stage"], "not_known", "{told}");
}

#[test]
fn nothing_is_sent_when_anything_is_not_as_permitted() {
    let place = place("refused");
    let cut = place.authorized(CUT);
    for own in ["", BEN] {
        let why = place.measure(own, &cut).unwrap_err();
        assert!(
            why.contains("may propose one") || why.contains("does not start it"),
            "{why}"
        );
    }
    let words = [
        "measure", &place.id, &cut, "--device", "desk-2", "--by", "ann", "--why", "x",
    ];
    assert!(place
        .case(ANN, &words)
        .unwrap_err()
        .contains("not the name that the action has"));
    place
        .system
        .set(|w| w.device["computerDnsName"] = json!("desk-9.example.com"));
    assert!(place
        .refused(&cut)
        .contains("carries the name `desk-9.example.com`"));
    let log = std::fs::read_to_string(place.dir.join("audit.jsonl")).unwrap();
    assert!(
        !log.contains("desk-9") && log.contains("did not fit"),
        "{log}"
    );
    place
        .system
        .set(|w| w.device["computerDnsName"] = json!("desk-1.example.com"));
    place
        .system
        .set(|w| w.device["onboardingStatus"] = json!("InsufficientInfo"));
    assert!(place.refused(&cut).contains("does not manage"));
    place.system.set(|w| w.device["id"] = json!("0000"));
    assert!(place.refused(&cut).contains("another device"));
    place.system.set(|w| w.device = json!([]));
    assert!(place.refused(&cut).contains("names no device"));

    let named = place.authorized(&["measure=release", "device=desk-1.example.com"]);
    assert!(place.refused(&named).contains("and not its name"));
    let absent = format!("device={}", "0".repeat(40));
    let absent = place.authorized(&["measure=release", &absent]);
    assert!(place.refused(&absent).contains("404 ResourceNotFound"));
    let nobody = place.authorized(&["measure=release", "system=none"]);
    assert!(place.refused(&nobody).contains("no [[manager]] `none`"));
    let other = place.authorized(&["measure=release", "system=other"]);
    assert!(place.refused(&other).contains("NOT_SET is not set"));
    let other = place.authorized(&["measure=isolate", "keeps=management_only", "system=other"]);
    assert!(place
        .refused(&other)
        .contains("`isolate` is not in `allow`"));
    assert!(place.state("o1").unwrap_err().contains("no order `o1`"));
    assert_eq!(place.system.started(), 0);
}

/// The case could not keep the answer, and the next question finds it. What cannot be written or seen whole is not sent.
#[test]
fn a_case_that_cannot_keep_the_answer_says_so_and_finds_it_later() {
    let place = place("keeps");
    let cut = place.authorized(CUT);
    let words = [
        "measure",
        &place.id,
        &cut,
        "--device",
        "desk-1.example.com",
        "--by",
        " ",
        "--why",
        "x",
    ];
    let unnamed = place.case(ANN, &words).unwrap_err();
    assert!(
        unnamed.contains("nothing was sent: `by` is empty"),
        "{unnamed}"
    );
    place.system.set(|w| w.more = true);
    assert!(place
        .refused(&cut)
        .contains("more measures than weapon reads"));
    place.system.set(|w| w.more = false);

    let objects = place
        .dir
        .join("audit.jsonl.cases")
        .join(&place.id)
        .join("objects");
    place.system.set(|w| w.shut = Some(objects.clone()));
    let lost = place.measure(ANN, &cut).unwrap_err();
    assert!(
        lost.contains("`o1` was sent, and the case did not keep the answer"),
        "{lost}"
    );
    allow(&objects, 0o700);
    place.system.set(|w| w.status = "Paused");
    let odd = place.state("o1").unwrap();
    assert!(
        odd["why"]
            .as_str()
            .unwrap()
            .contains("a state that weapon does not know"),
        "{odd}"
    );
    place.system.set(|w| w.status = "Succeeded");
    assert_eq!(place.state("o1").unwrap()["stage"], "confirmed");
}

/// An answer that says nothing of use stops the measure before it is sent, and so does a log that takes no more.
#[test]
fn an_answer_of_no_use_sends_nothing() {
    let place = place("useless");
    let cut = place.authorized(CUT);
    for (part, text, why) in [
        ("/token", "{}", "no token: the answer holds none"),
        ("/token", "<html>", "no token: the answer cannot be read"),
        ("/machines/", "{}", "names no device"),
        (
            "/machineactions?",
            "{}",
            "the list of measures cannot be read",
        ),
    ] {
        place.system.set(|w| w.instead = Some((part, text)));
        let told = place.refused(&cut);
        assert!(told.contains(why), "{told}");
    }
    place.system.set(|w| w.instead = None);
    // Nobody listens at the address of this one.
    let gone = place.authorized(&["measure=release", "system=away"]);
    let told = place.refused(&gone);
    assert!(
        told.contains("no token: the system was not reached"),
        "{told}"
    );

    let log = place.dir.join("audit.jsonl");
    allow(&log, 0o400);
    let told = place.refused(&cut);
    allow(&log, 0o600);
    assert!(told.contains("the audit log cannot be written"), "{told}");

    // Who is not in the configuration any more is not asked.
    place.measure(ANN, &cut).unwrap();
    let config = place.dir.join("weapon.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, text.replace("'edr'", "'renamed'")).unwrap();
    let told = place.state("o1").unwrap_err();
    assert!(told.contains("has no [[manager]] `edr`"), "{told}");
}

/// What the system knows twice, what another case sent and whose permission ended: all of that holds a measure back.
#[test]
fn a_measure_knows_of_the_other_cases_and_of_who_may_permit() {
    let mut place = place("others");
    let cut = place.authorized(CUT);
    place.system.set(|w| w.how = "lose");
    assert_eq!(place.measure(ANN, &cut).unwrap()["stage"], "not_known");
    place.system.set(|w| {
        let twin = w.actions[0].clone();
        w.actions.push(twin);
    });
    assert!(place
        .state("o1")
        .unwrap_err()
        .contains("more than one measure"));
    place.system.set(|w| w.actions.clear());
    let first = place.id.clone();
    let words = [
        "open",
        "Another",
        "--question",
        "q",
        "--client",
        "Nobody",
        "--synthetic",
    ];
    place.id = place.case(ANN, &words).unwrap()["case"]
        .as_str()
        .unwrap()
        .into();
    let same = place.authorized(CUT);
    let why = place.refused(&same);
    assert!(
        why.contains("the same was sent as `o1`") && why.contains(&first),
        "{why}"
    );

    let back = place.authorized(&["measure=release"]);
    let path = place.dir.join("weapon.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    // The name leads to another client now, who knows nothing of the order.
    std::fs::write(&path, config.replace("'a-tenant'", "'b-tenant'")).unwrap();
    let why = place
        .case("", &["measure-state", &first, "o1"])
        .unwrap_err();
    assert!(why.contains("was sent to another system"), "{why}");
    std::fs::write(&path, config.replace("id = 'ben'", "id = 'eve'")).unwrap();
    assert!(place
        .refused(&back)
        .contains("no longer a person of the configuration"));
    let log = std::fs::read_to_string(place.dir.join("audit.jsonl")).unwrap();
    assert!(log.contains("no longer a person"), "{log}");
}

#[test]
fn a_refusal_of_the_system_is_a_failure_and_may_be_tried_again() {
    let place = place("system");
    let cut = place.authorized(CUT);
    place.system.set(|w| w.how = "refuse");
    let told = place.measure(ANN, &cut).unwrap();
    assert_eq!(told["stage"], "failed");
    assert!(told["why"]
        .as_str()
        .unwrap()
        .contains("400 ActiveRequestAlreadyExists"));
    place.system.set(|w| w.how = "take");
    assert_eq!(place.measure(ANN, &cut).unwrap()["stage"], "accepted");
}

/// The person at the command or the browser may start one; a script and an assistant may not, whoever's token they hold.
#[test]
fn only_a_person_at_the_command_or_the_browser_starts_one() {
    let place = place("doors");
    let cut = place.authorized(CUT);
    let input = json!({ "case": place.id, "action": cut, "device": "desk-1.example.com", "by": "ann", "why": "x" });
    let call_tool = |name: &str, input: &Value| {
        let mut child = place.command(ANN);
        let child = child
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = child.spawn().unwrap();
        let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": input } });
        writeln!(child.stdin.take().unwrap(), "{call}").unwrap();
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap()
    };
    let rhai = |script: String| {
        std::fs::write(place.dir.join("one.rhai"), script).unwrap();
        let out = place
            .command(ANN)
            .arg("rhai")
            .arg("one.rhai")
            .output()
            .unwrap();
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    };
    assert!(
        call_tool("weapon_measure", &input).contains("a script and an assistant may propose one")
    );
    let why = rhai(format!("operate(\"measure\", parse_json(`{input}`))"));
    assert!(why.contains("may propose one"), "{why}");
    // Nor do they give the permission, with the token of the one who may.
    let facts =
        place.case("", &["show", &place.id, "statements"]).unwrap()["shown"][0]["facts"].clone();
    let item =
        json!({ "case": place.id, "kind": "action", "text": "Another", "facts": facts, "by": "a" });
    let proposed = rhai(format!("operate(\"state\", parse_json(`{item}`)).id"));
    let other = proposed.trim().trim_matches('"').to_string();
    let judged =
        |to: &str| json!({ "case": place.id, "item": other, "to": to, "by": "b", "why": "w" });
    assert!(!call_tool("weapon_review", &judged("reviewed")).contains("may propose one"));
    let permit = judged("authorized");
    assert!(call_tool("weapon_review", &permit).contains("may propose one"));
    let why = rhai(format!("operate(\"review\", parse_json(`{permit}`))"));
    assert!(why.contains("may propose one"), "{why}");
    assert_eq!(place.system.started(), 0);

    let mut serve = place.command("");
    serve.arg("serve");
    let server = common::serving(serve);
    let post = |path: &str, input: &Value| -> Value {
        let asked = ureq::post(&format!("{}{path}", server.url));
        let asked = asked.set("authorization", &format!("Bearer {ANN}"));
        asked.send_json(input).unwrap().into_json().unwrap()
    };
    assert_eq!(post("/measure", &input)["stage"], "accepted");
    // What became of it, everybody may ask who may read the case.
    place.system.set(|w| w.status = "InProgress");
    let order = json!({ "case": place.id, "order": "o1" });
    assert!(call_tool("weapon_measure_state", &order).contains("accepted"));
    assert!(rhai(format!(
        "operate(\"measure_state\", parse_json(`{order}`)).stage"
    ))
    .contains("accepted"));
    place.system.set(|w| w.status = "Succeeded");
    assert_eq!(post("/measure_state", &order)["stage"], "confirmed");
    assert_eq!(
        place.case("", &["measure-state", &place.id, "o1"]).unwrap()["stage"],
        "confirmed"
    );
    // Without the name of the device nothing is even asked.
    assert!(place.case(ANN, &["measure", &place.id, &cut]).is_err());
    let asked = place.case(NOBODY, &["measure-state", &place.id, "o1"]);
    assert_eq!(asked.unwrap()["stage"], "confirmed");
    assert!(place.refused(&cut).contains("confirmed"));
}

/// The script that the administrator uploads, in a real PowerShell and on processes that the test started.
#[test]
#[ignore = "needs PowerShell: scripts/neighbours.sh"]
fn the_script_ends_the_one_process_that_it_was_told() {
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../scripts/defender/weapon-end-process.ps1");
    let shell = |args: &[&str]| {
        let mut shell = Command::new("pwsh");
        let out = shell
            .args(["-NoProfile", "-NonInteractive"])
            .args(args)
            .output()
            .expect("pwsh");
        (
            out.status.code(),
            String::from_utf8(out.stdout).unwrap().trim().to_string(),
        )
    };
    let mut kept = Command::new("sleep").arg("300").spawn().unwrap();
    let mut ended = Command::new("sleep").arg("300").spawn().unwrap();
    let number = ended.id().to_string();
    // Somebody has to take note of its end, or its number stays.
    let waits = std::thread::spawn(move || ended.wait().unwrap());
    let asked = format!("$p = Get-Process -Id {number}; $p.StartTime.ToUniversalTime().ToString('o'); (Get-FileHash $p.Path).Hash.ToLower()");
    let (_, told) = shell(&["-Command", &asked]);
    let (started, hash) = told.split_once('\n').unwrap();
    let run = |started: &str, hash: &str| {
        shell(&["-File", script.to_str().unwrap(), &number, started, hash])
    };
    let another = (Some(3), r#"{"weapon":"another"}"#.to_string());
    assert_eq!(run(started, &"0".repeat(64)), another);
    assert_eq!(run("2020-01-01T00:00:00Z", hash), another);
    assert_eq!(
        run(started, hash),
        (Some(0), r#"{"weapon":"ended"}"#.into())
    );
    assert!(!waits.join().unwrap().success());
    assert!(
        kept.try_wait().unwrap().is_none(),
        "another process ended too"
    );
    assert_eq!(run(started, hash), (Some(3), r#"{"weapon":"gone"}"#.into()));
    kept.kill().unwrap();
    kept.wait().unwrap();
}
