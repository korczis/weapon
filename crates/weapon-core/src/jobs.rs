//! What a scanner's job tells while it runs, page by page.
//!
//! The scanner stays a separate process under its own licence and keeps judging scope and rate
//! itself. Which tool tells the events and where they stand in its answer is configuration
//! ([`JobEvents`]), so this module knows no scanner by name.

use serde::Serialize;
use serde_json::{json, Value};

use crate::config::JobEvents;
use crate::reactor::Event;
use crate::remote::Caller;

/// Events of a job after a cursor.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Page {
    pub events: Vec<Event>,
    pub cursor: u64,
    pub finished: bool,
}

/// Read one page of a job's events after `cursor`.
pub fn page(
    caller: &mut dyn Caller,
    remote: &str,
    at: &JobEvents,
    job: &str,
    cursor: u64,
) -> Result<Page, String> {
    let args = json!({ &at.job: job, &at.after: cursor, &at.limit: at.page, &at.wait: at.wait_ms });
    let answer = caller.call(remote, &at.tool, &args)?;
    let number = |place: &str| answer.pointer(place).and_then(Value::as_u64);
    let next = number(&at.cursor).ok_or_else(|| format!("{remote} answered no cursor"))?;
    let mut events = Vec::new();
    let missed = number(&at.missed).unwrap_or(0);
    if missed > 0 {
        let data = json!({ "job": job, "count": missed });
        events.push(Event::new(remote, "missed", data));
    }
    let told = answer.pointer(&at.events).and_then(Value::as_array);
    for event in told.into_iter().flatten() {
        let kind = event.pointer(&at.kind).and_then(Value::as_str);
        let mut data = event.pointer(&at.data).cloned().unwrap_or_default();
        if let Value::Object(fields) = &mut data {
            fields.insert("job".into(), job.into());
        }
        events.push(Event::new(remote, kind.unwrap_or("unknown"), data));
    }
    Ok(Page {
        events,
        cursor: next,
        finished: answer.pointer(&at.finished) == Some(&Value::Bool(true)),
    })
}

/// Follow a job to its end.
pub fn follow(
    remote: &str,
    job: &str,
    mut read: impl FnMut(u64) -> Result<Page, String>,
    mut each: impl FnMut(Event),
) -> Result<(), String> {
    let mut cursor = 0;
    loop {
        let page = read(cursor)?;
        if page.cursor < cursor {
            return Err(format!("{remote} moved the cursor of {job} backwards"));
        }
        cursor = page.cursor;
        page.events.into_iter().for_each(&mut each);
        if page.finished {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::Danger;

    struct Pages(Vec<Value>, Vec<Value>);

    impl Caller for Pages {
        fn check(&mut self, _: &str, _: &str) -> Result<Danger, String> {
            Ok(Danger::Low)
        }
        fn call(&mut self, remote: &str, tool: &str, args: &Value) -> Result<Value, String> {
            assert_eq!(self.check(remote, tool), Ok(Danger::Low));
            self.1.push(args["after"].clone());
            Ok(self.0.remove(0))
        }
    }

    fn all(pages: Vec<Value>) -> (Result<(), String>, Vec<Event>, Vec<Value>) {
        let mut pages = Pages(pages, Vec::new());
        let mut events = Vec::new();
        let table: crate::config::ScanTools =
            toml::from_str(include_str!("../../../federation/masscan.toml")).unwrap();
        let table = table.events.unwrap();
        let read = |cursor| page(&mut pages, "masscan", &table, "j1", cursor);
        let end = follow("masscan", "j1", read, |e| events.push(e));
        (end, events, pages.1)
    }

    #[test]
    fn follows_a_job_to_its_end() {
        let record = json!({ "ip": "192.0.2.1", "port": 80 });
        let (end, events, cursors) = all(vec![
            json!({ "cursor": 4, "missed": 2, "finished": false,
                    "events": [{ "seq": 4, "type": "record", "data": record }] }),
            json!({ "cursor": 4, "missed": 0, "finished": false, "events": [] }),
            json!({ "cursor": 5, "finished": true, "events": [{ "data": null }] }),
        ]);
        assert_eq!(end, Ok(()));
        assert_eq!(cursors, [json!(0), json!(4), json!(4)]);
        let names: Vec<_> = events.iter().map(|e| &*e.name).collect();
        assert_eq!(
            names,
            ["masscan.missed", "masscan.record", "masscan.unknown"]
        );
        assert_eq!(
            events[1].data,
            json!({ "ip": "192.0.2.1", "port": 80, "job": "j1" })
        );
    }

    #[test]
    fn a_broken_cursor_is_an_error() {
        assert!(all(vec![json!({})]).0.unwrap_err().contains("no cursor"));
        let back = vec![json!({ "cursor": 5 }), json!({ "cursor": 4 })];
        assert!(all(back).0.unwrap_err().contains("backwards"));
    }
}
