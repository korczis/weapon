//! Measures on managed devices, for a case: one is sent after a person permitted it and another one started it, and the
//! system is asked what became of it.
//!
//! The case is written before the system is asked. What no answer came to is not known, and is not sent again.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use weapon_cases::case::Artifact;
use weapon_cases::case::BY_A_PERSON;
use weapon_cases::measure::{Order, Sent, Stage, Told, Wanted};
use weapon_cases::Cases;

use crate::audit::{Ending, Start};
use crate::manager::{Fault, Manager, Said, Session};
use crate::operations::{hashed, object, text, Desk};

/// How long after the order was written it may still be sent. After that the system may already have been asked for it.
const HELD_UP: Duration = Duration::seconds(30);
const UNLOGGED: &str = "nothing was sent, because the audit log cannot be written";

/// How long one measure waits for another one that is being sent.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Take {
    case: String,
    action: String,
    #[serde(serialize_with = "hashed")]
    device: String,
    #[serde(serialize_with = "hashed")]
    by: String,
    #[serde(serialize_with = "hashed")]
    why: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Ask {
    case: String,
    order: String,
}

pub(crate) mod form {
    use super::*;

    pub fn take() -> Value {
        object(
            &["case", "action", "device", "by", "why"],
            json!({
                "case": text("The id of the case, from `open_case` or `cases`"),
                "action": { "type": "string", "pattern": "^m[0-9]+$", "description":
                    "The authorized action with a `measure`, such as m1. All that is sent stands in it" },
                "device": text("The name of the device once more, as the action has it"),
                "by": text("Who starts it. That has to be a person who shows a token of their own, and not the one who authorized it"),
                "why": text("The reason to do it now"),
            }),
            json!({ "case": "c-1-1", "action": "m1", "device": "desk-1", "by": "an analyst", "why": "It still sends" }),
        )
    }

    pub fn ask() -> Value {
        object(
            &["case", "order"],
            json!({
                "case": text("The id of the case, from `open_case` or `cases`"),
                "order": { "type": "string", "pattern": "^o[0-9]+$", "description": "The id that `measure` answered, such as o1" },
            }),
            json!({ "case": "c-1-1", "order": "o1" }),
        )
    }
}

impl Desk<'_> {
    fn manager(&self, wanted: &Wanted) -> Result<&Manager, String> {
        let mut all = self.cfg.managers.iter();
        let found = all.find(|m| m.name == wanted.system);
        let found = found
            .ok_or_else(|| format!("the configuration has no [[manager]] `{}`", wanted.system))?;
        if !found.allow.contains(&wanted.does) {
            return Err(format!(
                "`{}` is not in `allow` of the manager `{}`",
                wanted.does.word(),
                found.name
            ));
        }
        Ok(found)
    }

    /// Keep what the system said, and what it means for the order.
    fn hear(
        &self,
        shelf: &Cases,
        case: &str,
        order: &str,
        (system, said): (&Manager, &Said),
    ) -> Result<Value, String> {
        let bytes = format!("{:#}\n", said.answer);
        let simulated = ["", ", a simulated system"][usize::from(system.is_simulated())];
        let new = Artifact {
            id: String::new(),
            sha256: String::new(),
            bytes: 0,
            name: format!("{order}-{}.json", said.stage.word()),
            media: "application/json".into(),
            source: format!("{}{simulated}, measure {}", system.name, said.id),
            acquired: None,
            made: None,
        };
        let answer = shelf.add(case, new, bytes.as_bytes(), self.by())?.id;
        let told = Told {
            order: order.into(),
            stage: said.stage,
            remote: Some(said.id.clone()),
            answer: Some(answer.clone()),
            why: said.why.clone(),
        };
        shelf.told(case, told, self.by())?;
        Ok(
            json!({ "case": case, "id": order, "stage": said.stage, "why": said.why, "answer": answer }),
        )
    }

    pub(crate) fn measure(&self, asked: Take) -> Result<Value, String> {
        let refuse = |why: String| self.audit.refuse("measure", self.caller, json!(asked), why);
        if !self.by().is_a_person() {
            return Err(refuse(BY_A_PERSON.into()));
        }
        let shelf = self.shelf()?;
        let case = shelf.read(&asked.case)?;
        let wanted = case
            .permits(&asked.action, self.audit.who(), Utc::now())
            .map_err(refuse)?;
        let permitted = case
            .item(&asked.action)?
            .reviews
            .last()
            .and_then(|r| r.who.as_ref());
        self.cfg.still_a_person(permitted).map_err(refuse)?;
        if asked.device != wanted.device_name {
            return Err(refuse(
                "`device` is not the name that the action has; nothing was sent".into(),
            ));
        }
        let system = self.manager(&wanted).map_err(refuse)?;
        // To the end of this, so that what the system and the other cases say now still holds when it is sent.
        let _alone = shelf.sending(PATIENCE).map_err(refuse)?;
        if let Some((other, order)) = shelf.same_open(&case.id, &wanted).map_err(refuse)? {
            return Err(refuse(format!("the same was sent as `{order}` in the case `{other}`, which is still open; finish that one first")));
        }
        // What the system said of its devices is for the one who asks, and not for the log.
        let not = |fault: Fault| {
            refuse("nothing was sent: the system or the device did not fit".into());
            format!("nothing was sent: {}", fault.why())
        };
        let session = Session::open(system).map_err(not)?;
        let device = session.device(&wanted).map_err(not)?;
        if let Some(open) = session.busy(&wanted.device).map_err(not)? {
            return Err(refuse(format!(
                "nothing was sent: the system still works on `{open}` for this device"
            )));
        }

        // From here on the log and the case say that something may have happened.
        let detail = json!({ "request": asked, "system": system.name, "does": wanted.does });
        let begun = self.audit.begin(Start::Measure, self.caller, detail);
        let begun = begun.map_err(|e| format!("{UNLOGGED}: {e}"))?;
        let sent = shelf.order(
            &asked.case,
            Order {
                id: String::new(),
                item: asked.action.clone(),
                mark: String::new(),
                system: system.name.clone(),
                simulated: system.is_simulated(),
                address: system.address(),
                by: asked.by.clone(),
                why: asked.why.clone(),
            },
            self.by(),
        );
        let sent = match sent {
            Ok(sent) => sent,
            Err(why) => {
                begun.end(Ending::failed("the case did not take the order"));
                return Err(format!("nothing was sent: {why}"));
            }
        };
        let order = sent.order.id.clone();
        let started =
            in_time(&sent.at, Utc::now()).and_then(|()| session.start(&wanted, &sent.order.mark));
        let told = match started {
            Ok(said) => self.hear(&shelf, &asked.case, &order, (system, &said)),
            Err(fault) => {
                let stage = match fault {
                    Fault::Refused(_) => Stage::Failed,
                    Fault::Lost(_) => Stage::NotKnown,
                };
                let told = Told {
                    order: order.clone(),
                    stage,
                    remote: None,
                    answer: None,
                    why: fault.why().into(),
                };
                let why = fault.why();
                shelf.told(&asked.case, told, self.by()).map(
                    |()| json!({ "case": asked.case, "id": order, "stage": stage, "why": why }),
                )
            }
        };
        begun.end(match &told {
            Ok(told) => Ending::done()
                .with("order", order.as_str())
                .with("stage", told["stage"].as_str().unwrap_or_default()),
            Err(_) => Ending::failed("the case did not take the answer"),
        });
        // The order stands in the case, so the next question finds out what this one could not keep.
        let mut told = told.map_err(|why| {
            format!("`{order}` was sent, and the case did not keep the answer ({why}); ask for its state")
        })?;
        told["device"] = json!(device);
        told["simulated"] = json!(system.is_simulated());
        Ok(told)
    }

    pub(crate) fn measure_state(&self, asked: Ask) -> Result<Value, String> {
        let shelf = self.shelf()?;
        let case = shelf.read(&asked.case)?;
        let sent = case.order(&asked.order)?;
        let as_it_is = |stage: Stage, why: &str| json!({ "case": asked.case, "id": asked.order, "stage": stage, "why": why });
        let stage = sent.stage();
        if Stage::ALL.iter().all(|to| !stage.leads_to(*to)) {
            let why = sent.told.last().map_or("", |h| h.told.why.as_str());
            return Ok(as_it_is(stage, why));
        }
        let wanted = Wanted::of(&case.item(&sent.order.item)?.item.facts)?;
        let wanted = wanted.ok_or("the action of this order has no `measure`")?;
        // What was sent may be asked about, also after the client withdrew a permission for the future.
        let mut all = self.cfg.managers.iter();
        let system = all.find(|m| m.name == wanted.system);
        let system = system
            .ok_or_else(|| format!("the configuration has no [[manager]] `{}`", wanted.system))?;
        if system.address() != sent.order.address {
            return Err(format!("`{}` was sent to another system than the configuration names `{}` now; nobody was asked", asked.order, wanted.system));
        }
        let unknown = |fault: Fault| {
            format!(
                "the state of `{}` is not known: {}",
                asked.order,
                fault.why()
            )
        };
        let session = Session::open(system).map_err(unknown)?;
        let (said, whole) = match sent.remote() {
            Some(id) => (Some(session.state(&wanted, id).map_err(unknown)?), true),
            None => session.find(&wanted, &sent.order.mark).map_err(unknown)?,
        };
        match said {
            Some(said) if said.stage == stage && knows(sent, &said) => Ok(as_it_is(stage, &said.why)),
            Some(said) => self.change("measure_state", &asked, |shelf| {
                self.hear(shelf, &asked.case, &asked.order, (system, &said))
            }),
            None if whole && settled(&sent.at, Utc::now(), system.settles()) => self.change("measure_state", &asked, |shelf| {
                let why = "the system lists every measure of the device, and this one is not among them";
                let told = Told {
                    order: asked.order.clone(),
                    stage: Stage::Absent,
                    remote: None,
                    answer: None,
                    why: why.into(),
                };
                shelf.told(&asked.case, told, self.by())?;
                Ok(as_it_is(Stage::Absent, why))
            }),
            None => Ok(as_it_is(stage, "the system does not list it yet; ask again ten minutes after it was sent")),
        }
    }
}

/// A computer that slept between the order and the sending sends nothing: somebody may have found by now that it never arrived.
fn in_time(at: &str, now: DateTime<Utc>) -> Result<(), Fault> {
    let late = || {
        Fault::Refused("weapon was held up after it had written the order, and sent nothing".into())
    };
    (!settled(at, now, HELD_UP)).then_some(()).ok_or_else(late)
}

/// Whether the case holds already what was said now.
fn knows(sent: &Sent, said: &Said) -> bool {
    let last = sent.told.last().map(|h| &h.told);
    last.is_some_and(|t| t.why == said.why && t.remote.as_deref() == Some(&said.id))
}

fn settled(at: &str, now: DateTime<Utc>, settles: Duration) -> bool {
    DateTime::parse_from_rfc3339(at).is_ok_and(|at| now.signed_duration_since(at) >= settles)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_that_was_held_up_is_not_sent() {
        let at = "2027-01-02T10:00:00Z";
        let after = |seconds| {
            in_time(
                at,
                at.parse::<DateTime<Utc>>().unwrap() + Duration::seconds(seconds),
            )
        };
        assert!(after(29).is_ok());
        assert!(after(30).is_err_and(|f| f.why().contains("sent nothing")));
    }
}
