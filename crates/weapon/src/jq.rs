//! `weapon_jq`: the one local program that answers over MCP, on data that the call carries (ADR 0030).
//!
//! It is no operation, so neither HTTP, a page nor a script has it. Only [`crate::mcp::run`] holds what starts
//! weapon again and makes the door; the tool refuses everybody who comes without.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::{Mutex, Semaphore};
use weapon_arsenal::gate::{MCP_LONGEST, UNKNOWN};
use weapon_arsenal::{catalog, Asked, Door, Values};
use weapon_flow::local::{self, Work, MOST_ANSWER, MOST_INPUT};
use weapon_flow::server::Again;
use weapon_flow::turn::Turn;

use crate::app::{message, AppState};

/// The name of the tool, and of the program.
pub(crate) const NAME: &str = "weapon_jq";
const TOOL: &str = "jq";
const CALLER: &str = "mcp";
/// The value of a call that is no value of the program: the text to work on.
const INPUT: &str = "input";

/// How many runs wait in this server for the one place on the machine, and how long each may.
const MOST_WAITING: usize = 2;
const LONGEST_WAIT: Duration = Duration::from_secs(10);
/// How often the place is asked for. Another process says nothing when it leaves it.
const AGAIN: Duration = Duration::from_millis(50);

/// Why somebody who did not come over `weapon mcp` gets nothing.
pub(crate) const NO_DOOR: &str = "`weapon_jq` answers only over the MCP server of weapon";

/// The tool as `tools/list` tells it. The switches and the filter are those of the program. The input is
/// text, where the command line takes a file.
pub(crate) fn tool() -> Value {
    let schema = catalog::get(TOOL).map(|tool| tool.schema());
    let mut schema = schema.unwrap_or_default();
    schema["properties"][INPUT] = json!({ "type": "string", "maxLength": MOST_INPUT,
        "description": "The JSON text to work on, itself and not the name of a file" });
    schema["required"] = json!(["filter", INPUT]);
    let about = format!(
        "Run a jq filter on the JSON text you send; closed until the operator sets `jq = true` under `[mcp]`. \
         It reads no file. At most {} KiB in and {} KiB out, {MCP_LONGEST} seconds, one run at a time on the machine",
        MOST_INPUT >> 10, MOST_ANSWER >> 10
    );
    json!({ "name": NAME, "description": about, "inputSchema": schema })
}

/// What a call asks for, and its input where that is a text. A value of another kind is none, and the gate
/// says what it wants instead.
fn read(params: &Value, door: Door) -> (Asked, Option<String>) {
    let given = params["arguments"].as_object().into_iter().flatten();
    let given = given.filter(|(name, _)| *name != INPUT);
    let text = |name: &str, value: &Value| match value {
        Value::String(text) if name == "filter" => text.clone(),
        Value::Bool(on) if name != "filter" => on.to_string(),
        _ => String::new(),
    };
    let input = params["arguments"][INPUT].as_str().map(String::from);
    let values = given.map(|(name, value)| (name.clone(), text(name, value)));
    let asked = Asked {
        tool: TOOL.into(),
        target: String::new(),
        limits: None,
        given: Some(Values {
            values: values.collect(),
            seconds: MCP_LONGEST,
            door,
            bytes: input.as_ref().map(|input| input.len() as u64),
        }),
    };
    (asked, input)
}

/// Whether the input can be worked on, and whether all around the arguments is known.
fn fits(params: &Value, input: Option<String>) -> Result<String, String> {
    let known = ["name", "arguments", "_meta"];
    let mut names = params.as_object().into_iter().flatten();
    if !names.all(|(name, _)| known.contains(&name.as_str())) {
        return Err(UNKNOWN.into());
    }
    let missing = "`jq` needs `input`, the JSON text itself; it reads no file and no stdin";
    let input = input.ok_or(missing)?;
    match input.len() <= MOST_INPUT {
        true => Ok(input),
        false => Err(format!("`input` has more than {} KiB", MOST_INPUT >> 10)),
    }
}

/// Those of this server that wait for the place, in their order.
struct Queue {
    waiting: Semaphore,
    next: Mutex<()>,
}

impl Queue {
    fn new() -> Self {
        Self {
            waiting: Semaphore::new(MOST_WAITING),
            next: Mutex::default(),
        }
    }

    /// The place, as soon as `take` gives it. Whoever finds two waiting already is refused at once.
    async fn place<T, F>(&self, take: impl Fn() -> F) -> Result<T, String>
    where
        F: Future<Output = Result<Option<T>, String>>,
    {
        // Somebody who waits comes first.
        if self.waiting.available_permits() == MOST_WAITING {
            if let Some(place) = take().await? {
                return Ok(place);
            }
        }
        let busy = "one `jq` over MCP runs at a time on this machine, and others wait already; ask again later";
        let _waits = self.waiting.try_acquire().map_err(|_| busy)?;
        let _next = self.next.lock().await;
        loop {
            if let Some(place) = take().await? {
                return Ok(place);
            }
            tokio::time::sleep(AGAIN).await;
        }
    }
}

/// No longer than [`LONGEST_WAIT`].
async fn soon<T>(
    longest: Duration,
    wait: impl Future<Output = Result<T, String>>,
) -> Result<T, String> {
    let late = |_| {
        format!(
            "another `jq` or other calls left no place for {} seconds; ask again later",
            longest.as_secs()
        )
    };
    tokio::time::timeout(longest, wait).await.map_err(late)?
}

/// What [`crate::mcp::run`] holds to answer the tool.
pub(crate) struct Jq {
    state: AppState,
    again: Again,
    /// The turns of all calls of this server.
    turns: Arc<Semaphore>,
    queue: Queue,
}

impl Jq {
    pub(crate) fn new(state: AppState, again: Again, turns: Arc<Semaphore>) -> Self {
        let queue = Queue::new();
        Self {
            state,
            again,
            turns,
            queue,
        }
    }

    /// The text of the answer, and whether it is an error.
    pub(crate) async fn answer(&self, params: &Value, door: Door) -> (String, bool) {
        match self.work(params, door).await {
            Ok(told) => (told.to_string(), false),
            Err(why) => (why, true),
        }
    }

    async fn work(&self, params: &Value, door: Door) -> Result<Value, String> {
        let (asked, input) = read(params, door);
        let detail = asked.logged();
        let state = &self.state;
        state
            .may_orchestrate("arsenal", CALLER, detail.clone())
            .await?;
        // Judged here too, so that a refusal is told before anything waits. The guard judges it itself.
        let (own, again, judged) = (state.clone(), self.again.clone(), asked.clone());
        let judge = move || {
            let (now, vars) = (chrono::Utc::now(), again.vars);
            weapon_arsenal::clear(&own.cfg, own.audit, CALLER, &judged, now, vars).map(drop)
        };
        blocking(judge).await?;
        let ready = match fits(params, input) {
            Ok(input) => soon(LONGEST_WAIT, self.ready())
                .await
                .map(|(place, turn)| (input, place, turn)),
            Err(why) => Err(why),
        };
        let (input, place, _turn) = match ready {
            Ok(ready) => ready,
            Err(why) => return Err(state.refuse("arsenal", CALLER, detail, &why).await),
        };
        let wait = state.wait();
        let (gone, own, again) = (wait.stop(), state.clone(), self.again.clone());
        let run = move || {
            let work = Work {
                cfg: &own.cfg,
                audit: &own.audit,
                caller: CALLER,
                asked: &asked,
                input,
                gone: &gone,
                place,
            };
            local::work(&again, work)
        };
        blocking(run).await
    }

    /// The place on the machine, and only then one of the turns of this server, so that a run which waits
    /// holds up no other tool.
    async fn ready(&self) -> Result<(Turn, tokio::sync::OwnedSemaphorePermit), String> {
        let place = self.queue.place(|| blocking(Turn::place)).await?;
        let turn = self.turns.clone().acquire_owned().await;
        turn.map(|turn| (place, turn)).map_err(message)
    }
}

/// Do something that waits for files and processes on a thread of its own.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let done = tokio::task::spawn_blocking(work).await;
    done.map_err(message).and_then(|done| done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A wider reach is not behind the key that somebody set for this. A new field needs a key of its own.
    #[test]
    fn the_tool_takes_these_fields_and_no_others() {
        let tool = tool();
        let fields = tool["inputSchema"]["properties"].as_object().unwrap();
        let mut kinds: Vec<_> = fields
            .iter()
            .map(|(name, field)| (name.as_str(), field["type"].as_str().unwrap()))
            .collect();
        kinds.sort_unstable();
        let wanted = [
            ("exit-status", "boolean"),
            ("filter", "string"),
            ("input", "string"),
            ("null-input", "boolean"),
            ("raw-input", "boolean"),
            ("raw-output", "boolean"),
            ("slurp", "boolean"),
            ("sort-keys", "boolean"),
        ];
        assert_eq!(kinds, wanted);
        let schema = &tool["inputSchema"];
        assert_eq!(schema["required"], json!(["filter", "input"]));
        assert_eq!(schema["additionalProperties"], false);
        assert_eq!(schema["properties"]["input"]["maxLength"], 262_144);
        let about = tool["description"].as_str().unwrap();
        assert!(about.contains("`jq = true` under `[mcp]`") && about.contains("256 KiB"));
    }

    /// weapon that is gone, or that says nothing it is asked for, is an error and no empty answer.
    #[tokio::test]
    async fn a_weapon_that_does_not_start_again_is_told() {
        let dir = crate::app::tests::empty_root();
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::os::unix::fs::symlink("/bin/cat", bin.join("jq")).unwrap();
        let mut cfg = weapon_core::Config {
            root: dir.join("root"),
            audit_log: dir.join("audit.jsonl"),
            ..Default::default()
        };
        cfg.mcp.jq = true;
        let params = json!({ "arguments": { "filter": ".", "input": "{}" } });
        for (program, wanted) in [
            ("/nowhere/weapon", "was not started"),
            ("/usr/bin/false", "was not run"),
        ] {
            let again = Again {
                program: program.into(),
                args: Vec::new(),
                vars: vec![("PATH".into(), bin.clone().into())],
                counted: Arc::default(),
            };
            let jq = Jq::new(
                AppState::new(cfg.clone()),
                again,
                Arc::new(Semaphore::new(1)),
            );
            let (why, failed) = jq.answer(&params, Door::Mcp).await;
            assert!(failed && why.contains(wanted), "{why}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn two_wait_in_their_order_and_a_third_is_told_to_come_later() {
        let queue = Arc::new(Queue::new());
        let free = Arc::new(AtomicUsize::new(0));
        let take = {
            let free = free.clone();
            move || {
                let free = free.clone();
                async move {
                    let one = |n: usize| n.checked_sub(1);
                    let taken = free.fetch_update(Ordering::SeqCst, Ordering::SeqCst, one);
                    Ok(taken.ok())
                }
            }
        };
        let mut waits = Vec::new();
        for _ in 0..2 {
            let (own, take) = (queue.clone(), take.clone());
            waits.push(tokio::spawn(async move { own.place(take).await }));
            tokio::time::sleep(AGAIN).await;
        }
        let why = queue.place(&take).await.unwrap_err();
        assert!(why.contains("others wait already"), "{why}");
        free.store(1, Ordering::SeqCst);
        let second = waits.pop().unwrap();
        assert_eq!(waits.pop().unwrap().await.unwrap(), Ok(1));
        assert!(!second.is_finished());
        // The one that waits comes before one that asks only now.
        free.store(1, Ordering::SeqCst);
        let (third, second) = tokio::join!(
            soon(AGAIN * 4, queue.place(&take)),
            tokio::time::timeout(LONGEST_WAIT, second)
        );
        assert!(third.unwrap_err().contains("left no place for 0 seconds"));
        assert_eq!(second.unwrap().unwrap(), Ok(1));
        free.store(1, Ordering::SeqCst);
        assert_eq!(queue.place(&take).await, Ok(1));
        // A place that cannot be asked for is no wait.
        let fails = || async { Err::<Option<()>, _>("no lock".to_string()) };
        assert_eq!(queue.place(fails).await, Err("no lock".into()));
    }

    /// Of two that came, the first fails to get it and says so at its place in the row too.
    #[tokio::test]
    async fn a_place_that_fails_while_somebody_waits_ends_the_wait() {
        let (queue, asked) = (Queue::new(), AtomicUsize::new(0));
        let take = || async {
            match asked.fetch_add(1, Ordering::SeqCst) {
                0 | 1 => Ok(None::<()>),
                _ => Err("no lock".to_string()),
            }
        };
        assert_eq!(queue.place(take).await, Err("no lock".into()));
        assert_eq!(queue.waiting.available_permits(), MOST_WAITING);
    }
}
