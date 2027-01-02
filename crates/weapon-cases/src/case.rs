//! The state that the lines of a case add up to, and what may be added to it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use chrono::{DateTime, Utc};

use crate::cite::Cite;
use crate::custody::{Act, Handling, Step};
use crate::item::{self, Course, State};
use crate::journal::Line;
use crate::measure::{Heard, Order, Sent, Stage, Told, Wanted, HOLDS};
use crate::outcome::{self, Outcome};
use crate::pack::{pack, Access};
use crate::who::{eyes, By, Eyes, Kind, Who};

/// The question of a client and its bounds.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Opened {
    pub title: String,
    pub question: String,
    /// Whose case it is, in the words of the one who opened it.
    pub client: String,
    /// What may be looked at. weapon shows it and cannot judge a document by it.
    #[serde(default)]
    pub scope: String,
    /// The service whose steps the case follows, and the version of its method.
    #[serde(default)]
    pub pack: Option<Method>,
    /// A constructed example and nobody's case. Every report says so.
    #[serde(default)]
    pub synthetic: bool,
    /// After how many days the client wants the case deleted.
    #[serde(default)]
    pub keep_days: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Method {
    pub id: String,
    pub version: u32,
}

/// Bytes that belong to the case. The hash says that they are the same bytes, not that they are true.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Artifact {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub bytes: u64,
    pub name: String,
    pub media: String,
    /// Who or what it comes from.
    pub source: String,
    /// When it was acquired there, which is not when it was put into the case.
    #[serde(default)]
    pub acquired: Option<String>,
    /// Nothing for an original.
    #[serde(default)]
    pub made: Option<Made>,
}

/// What an artifact was made from. The run says by which program.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Made {
    pub from: Vec<String>,
    pub run: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    #[serde(default)]
    pub id: String,
    pub kind: String,
    pub text: String,
    #[serde(default)]
    pub facts: BTreeMap<String, String>,
    #[serde(default)]
    pub supports: Vec<Cite>,
    #[serde(default)]
    pub contradicts: Vec<Cite>,
    /// The item of the same kind that this one corrects. The old one stays readable.
    #[serde(default)]
    pub replaces: Option<String>,
    /// Who says it, as it was written. Whom weapon verified stands beside it in [`Judged::who`].
    pub by: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Review {
    pub item: String,
    pub to: State,
    pub by: String,
    pub why: String,
    #[serde(default)]
    pub supports: Vec<Cite>,
}

/// One program at work, one import, or one source that somebody asked. Its outcome and its exit code are two things.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Run {
    #[serde(default)]
    pub id: String,
    pub tool: String,
    pub version: String,
    pub inputs: Vec<String>,
    pub outcome: Outcome,
    #[serde(default)]
    pub code: Option<i32>,
    pub began: String,
    pub ended: String,
    /// What was asked for, and what the answer leaves out.
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub limits: String,
    /// Who asked the source `tool` outside weapon and says how it answered. weapon did not see it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<String>,
}

/// One line of a case.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "what", content = "of", rename_all = "snake_case")]
pub enum Entry {
    Opened(Opened),
    Artifact(Artifact),
    Item(Item),
    Review(Review),
    Run(Run),
    Handling(Handling),
    /// A measure on a device, before it is sent.
    Order(Order),
    Told(Told),
}

/// An item and what became of it.
#[derive(Clone, Debug, Serialize)]
pub struct Judged {
    #[serde(flatten)]
    pub item: Item,
    pub at: String,
    /// Who added it, if they showed who they are.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub who: Option<Who>,
    pub state: State,
    pub reviews: Vec<Dated>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaced_by: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Dated {
    pub at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub who: Option<Who>,
    /// Whether another person reviewed than the one who added the item.
    pub eyes: Eyes,
    #[serde(flatten)]
    pub review: Review,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Case {
    pub id: String,
    pub opened: Opened,
    pub since: String,
    /// The hash of the last line this state was made from, and how many there are.
    pub head: String,
    pub lines: usize,
    pub artifacts: Vec<Artifact>,
    pub items: Vec<Judged>,
    pub runs: Vec<Run>,
    /// The measures that were sent to a management system, with what it said.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub orders: Vec<Sent>,
    /// The way of the material, step by step.
    pub custody: Vec<Step>,
    /// The hash of each line.
    #[serde(skip)]
    pub hashes: Vec<String>,
}

fn next<'a>(prefix: &str, ids: impl Iterator<Item = &'a String>) -> String {
    let number = |id: &String| id.strip_prefix(prefix)?.parse::<usize>().ok();
    format!("{prefix}{}", ids.filter_map(number).max().unwrap_or(0) + 1)
}

fn filled(all: &[(&str, &str)]) -> Result<(), String> {
    let empty = all.iter().find(|(_, text)| text.trim().is_empty());
    empty.map_or(Ok(()), |(name, _)| Err(format!("`{name}` is empty")))
}

pub const BY_A_PERSON: &str = "a measure is authorized, started and closed by a person with a token of their own, on the command line or over HTTP; a script and an assistant may propose one";

impl Case {
    pub fn of(id: &str, lines: &[Line], head: &str) -> Self {
        let mut case = Self {
            id: id.into(),
            head: head.into(),
            lines: lines.len(),
            hashes: lines.iter().skip(1).map(|l| l.prev.clone()).collect(),
            ..Self::default()
        };
        case.hashes.extend((!lines.is_empty()).then(|| head.into()));
        for line in lines {
            case.take(line);
        }
        case
    }

    /// Lines are judged before they are written and taken as they stand here, so a rule that is changed
    /// later rewrites no history.
    fn take(&mut self, line: &Line) {
        let (at, who) = (line.at.as_str(), line.who.clone());
        match line.entry.clone() {
            Entry::Opened(opened) => (self.opened, self.since) = (opened, at.into()),
            Entry::Artifact(artifact) => {
                let what = ["received", "made"][usize::from(artifact.made.is_some())];
                self.step(line, what, &artifact.id, None);
                self.artifacts.push(artifact);
            }
            Entry::Run(run) => {
                self.step(line, "processed", &run.id, None);
                self.runs.push(run);
            }
            Entry::Handling(handling) => {
                if handling.act == Act::RetentionChanged {
                    self.opened.keep_days = handling.keep_days;
                }
                let id = handling.id.clone();
                self.step(line, handling.act.word(), &id, Some(handling));
            }
            Entry::Order(order) => self.orders.push(Sent {
                at: at.into(),
                who,
                order,
                told: Vec::new(),
            }),
            Entry::Told(told) => {
                for sent in self.orders.iter_mut().filter(|s| s.order.id == told.order) {
                    sent.told.push(Heard {
                        at: at.into(),
                        told: told.clone(),
                    });
                }
            }
            Entry::Item(item) => {
                let old = self
                    .items
                    .iter_mut()
                    .find(|i| Some(&i.item.id) == item.replaces.as_ref());
                if let Some(old) = old {
                    old.replaced_by = Some(item.id.clone());
                }
                let (at, state) = (at.into(), State::Draft);
                self.items.push(Judged {
                    item,
                    at,
                    who,
                    state,
                    reviews: Vec::new(),
                    replaced_by: None,
                });
            }
            Entry::Review(review) => {
                for judged in self.items.iter_mut().filter(|i| i.item.id == review.item) {
                    judged.state = review.to;
                    judged.reviews.push(Dated {
                        at: at.into(),
                        who: who.clone(),
                        eyes: eyes(judged.who.as_ref(), who.as_ref()),
                        review: review.clone(),
                    });
                }
            }
        }
    }

    fn step(&mut self, line: &Line, what: &'static str, id: &str, handling: Option<Handling>) {
        self.custody.push(Step {
            line: line.n,
            entered: line.at.clone(),
            who: line.who.clone(),
            what,
            id: id.into(),
            handling,
        });
    }

    fn handlings(&self) -> impl Iterator<Item = &Handling> {
        self.custody.iter().filter_map(|s| s.handling.as_ref())
    }

    pub(crate) fn handling_to_add(&self, mut new: Handling) -> Result<Handling, String> {
        filled(&[("by", &new.by), ("why", &new.why)])?;
        for id in &new.artifacts {
            self.artifact(id)?;
        }
        if let Some(at) = new.at.as_ref().filter(|at| !item::is_time(at)) {
            return Err(format!(
                "`at` is a date or a time with its zone, not `{at}`"
            ));
        }
        let fits = |given: bool, act: Act, name: &str| match (given, new.act == act) {
            (true, false) => Err(format!("`{name}` belongs to {}", act.word())),
            (false, true) => Err(format!("{} needs `{name}`", act.word())),
            _ => Ok(()),
        };
        let named = new.to.as_ref().is_some_and(|to| !to.trim().is_empty());
        fits(named, Act::HandedOver, "to")?;
        fits(new.of.is_some(), Act::ReceiptConfirmed, "of")?;
        fits(new.keep_days.is_some(), Act::RetentionChanged, "keep_days")?;
        if let Some(of) = &new.of {
            let handed = |h: &Handling| h.id == *of && h.act == Act::HandedOver;
            if !self.handlings().any(handed) {
                return Err(format!("this case has no handover `{of}`"));
            }
        }
        new.id = next("k", self.handlings().map(|h| &h.id));
        Ok(new)
    }

    pub fn artifact(&self, id: &str) -> Result<&Artifact, String> {
        let found = self.artifacts.iter().find(|a| a.id == id);
        found.ok_or_else(|| format!("this case has no artifact `{id}`"))
    }

    pub fn item(&self, id: &str) -> Result<&Judged, String> {
        let found = self.items.iter().find(|i| i.item.id == id);
        found.ok_or_else(|| format!("this case has no item `{id}`"))
    }

    pub fn run(&self, id: &str) -> Result<&Run, String> {
        let found = self.runs.iter().find(|r| r.id == id);
        found.ok_or_else(|| format!("this case has no run `{id}`"))
    }

    /// The items that hold: those that nothing replaced and nobody rejected.
    pub fn standing(&self) -> impl Iterator<Item = &Judged> {
        self.items
            .iter()
            .filter(|i| i.replaced_by.is_none() && i.state != State::Rejected)
    }

    /// The same, of one kind.
    pub fn of_kind<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Judged> {
        self.standing().filter(move |i| i.item.kind == kind)
    }

    /// The events, the earliest first; one without a readable time does not get into a case.
    pub fn timeline(&self) -> Vec<&Judged> {
        let mut events: Vec<_> = self.of_kind("event").collect();
        events.sort_by_key(|e| e.item.facts.get("at").and_then(|at| item::moment(at)));
        events
    }

    /// Judge an artifact and give it its id. The same bytes from the same place are the same artifact.
    pub(crate) fn artifact_to_add(
        &self,
        mut new: Artifact,
    ) -> Result<Result<Artifact, String>, String> {
        filled(&[
            ("name", &new.name),
            ("media", &new.media),
            ("source", &new.source),
        ])?;
        if let Some(at) = new.acquired.as_ref().filter(|at| !item::is_time(at)) {
            return Err(format!(
                "`acquired` is a date or a time with its zone, not `{at}`"
            ));
        }
        if let Some(made) = &new.made {
            self.run(&made.run)?;
            for from in &made.from {
                self.artifact(from)?;
            }
        }
        let origin = |a: &Artifact| a.made.as_ref().map(|m| m.from.clone());
        let same = |a: &&Artifact| {
            a.sha256 == new.sha256
                && a.source == new.source
                && a.name == new.name
                && origin(a) == origin(&new)
        };
        if let Some(old) = self.artifacts.iter().find(same) {
            return Ok(Err(old.id.clone()));
        }
        new.id = next("a", self.artifacts.iter().map(|a| &a.id));
        Ok(Ok(new))
    }

    /// The sources that somebody asked. One that was asked the same thing again counts with its last answer.
    pub fn sources(&self) -> Vec<&Run> {
        let asked = || self.runs.iter().filter(|r| r.by.is_some());
        let same = |a: &Run, b: &Run| a.tool == b.tool && a.scope == b.scope;
        let last = |(at, one): &(usize, &Run)| !asked().skip(at + 1).any(|later| same(one, later));
        asked()
            .enumerate()
            .filter(last)
            .map(|(_, one)| one)
            .collect()
    }

    /// What all the sources say together, if any was asked.
    pub fn together(&self) -> Option<Outcome> {
        let all: Vec<_> = self.sources().iter().map(|r| r.outcome).collect();
        (!all.is_empty()).then(|| outcome::together(&all))
    }

    pub(crate) fn run_to_add(&self, mut new: Run) -> Result<Run, String> {
        filled(&[("tool", &new.tool)])?;
        let service = self.opened.pack.as_ref().and_then(|m| pack(&m.id).ok());
        let mut registers = service.into_iter().flat_map(|p| &p.registers);
        if registers.any(|r| r.access == Access::Shown && r.is(&new.tool)) {
            return Err(format!(
                "no case keeps an answer of `{}`: the people of the case show it to each other",
                new.tool
            ));
        }
        match &new.by {
            None => filled(&[("version", &new.version)])?,
            Some(by) => {
                filled(&[("by", by), ("asked", &new.scope)])?;
                if new.outcome.is_whole() && new.inputs.is_empty() {
                    return Err(format!(
                        "`{}` needs `answers`, the artifact that holds what the source answered",
                        new.outcome.word()
                    ));
                }
            }
        }
        for input in &new.inputs {
            self.artifact(input)?;
        }
        for (name, at) in [("began", &new.began), ("ended", &new.ended)] {
            if !item::is_time(at) {
                return Err(format!("`{name}` is a time with its zone, not `{at}`"));
            }
        }
        new.id = next("x", self.runs.iter().map(|r| &r.id));
        Ok(new)
    }

    /// Judge an item by its kind and give it its id. Its places are judged where the bytes are.
    pub(crate) fn item_to_add(&self, mut new: Item, by: By) -> Result<Item, String> {
        let kind = item::kind(&new.kind)?;
        filled(&[("text", &new.text), ("by", &new.by)])?;
        let known = |id: &str| self.item(id).ok().map(|i| i.item.kind.as_str());
        kind.check(&new.facts, known)?;
        if kind.needs_support(&new.facts) && new.supports.is_empty() {
            return Err(format!(
                "a {} needs `supports`, a place in an artifact such as a1#L4; without one it is a hypothesis or a question",
                kind.name
            ));
        }
        if let Some(old) = &new.replaces {
            let old = self.item(old)?;
            if old.item.kind != new.kind {
                return Err(format!(
                    "`{}` is a {} and no {}",
                    old.item.id, old.item.kind, new.kind
                ));
            }
            if let Some(sent) = self.last_order(&old.item.id) {
                return Err(format!(
                    "`{}` was sent as `{}`, so it stays; write another action beside it",
                    old.item.id, sent.order.id
                ));
            }
            let permitted =
                old.state == State::Authorized && old.item.facts.contains_key("measure");
            if permitted && !by.is_a_person() {
                return Err(BY_A_PERSON.into());
            }
            if let Some(newer) = &old.replaced_by {
                return Err(format!(
                    "`{}` was replaced by `{newer}` already",
                    old.item.id
                ));
            }
        }
        new.id = next(kind.prefix, self.items.iter().map(|i| &i.item.id));
        Ok(new)
    }

    pub(crate) fn review_to_add(&self, new: Review, by: By) -> Result<Review, String> {
        let judged = self.item(&new.item)?;
        filled(&[("by", &new.by), ("why", &new.why)])?;
        if let Some(newer) = &judged.replaced_by {
            return Err(format!(
                "`{}` was replaced by `{newer}`; review that one",
                new.item
            ));
        }
        let kind = item::kind(&judged.item.kind)?;
        if !judged.state.leads_to(new.to, kind.course) {
            let from = |to: &&State| judged.state.leads_to(**to, kind.course);
            let all: Vec<_> = State::ALL.iter().filter(from).map(|s| s.word()).collect();
            let ways = match all.is_empty() {
                true => "nothing; correct it with a new item that `replaces` it".into(),
                false => all.join(", "),
            };
            let (state, to) = (judged.state.word(), new.to.word());
            return Err(format!(
                "`{}` is {state} and cannot become {to}; it leads to {ways}",
                new.item
            ));
        }
        // That it may be sent, was done or is given up decides what reaches a device, so nobody but a person says it.
        if judged.item.facts.contains_key("measure") && new.to != State::Reviewed {
            if !by.is_a_person() {
                return Err(BY_A_PERSON.into());
            }
            let last = self.last_order(&new.item);
            let open = last.filter(|s| !s.stage().may_repeat());
            if new.to == State::Performed && open.is_none() {
                return Err(format!("`{}` was never sent, or the last try came to nothing, so nobody can say that it was performed", new.item));
            }
            // This also ends the order, whatever the system says of it or no longer says.
            if let Some(sent) =
                open.filter(|_| judged.state == State::Authorized && new.supports.is_empty())
            {
                return Err(format!("`{}` was sent as `{}`, so it needs `supports`: a place that shows how the device stands", new.item, sent.order.id));
            }
        }
        if new.to.needs_support() && new.supports.is_empty() {
            return Err(format!(
                "{} needs `supports`: a place that shows it",
                new.to.word()
            ));
        }
        if let Some(why) = kind
            .too_weak(&judged.item.facts)
            .filter(|_| new.to == State::Confirmed)
        {
            return Err(format!("`{}` cannot be confirmed: {why}", new.item));
        }
        Ok(new)
    }

    pub fn order(&self, id: &str) -> Result<&Sent, String> {
        let found = self.orders.iter().find(|s| s.order.id == id);
        found.ok_or_else(|| format!("this case has no order `{id}`"))
    }

    /// The last order that an action led to.
    pub fn last_order(&self, item: &str) -> Option<&Sent> {
        self.orders.iter().rev().find(|s| s.order.item == item)
    }

    /// The measure that an action permits now, to the person who starts it. Somebody else permitted it, and both
    /// showed who they are.
    pub fn permits(
        &self,
        item: &str,
        starts: Option<&Who>,
        now: DateTime<Utc>,
    ) -> Result<Wanted, String> {
        let judged = self.item(item)?;
        let wanted = Wanted::of(&judged.item.facts)?
            .filter(|_| judged.item.kind == "action")
            .ok_or_else(|| {
                format!("`{item}` is no action with a `measure`, so a person carries it out")
            })?;
        if let Some(newer) = &judged.replaced_by {
            return Err(format!("`{item}` was replaced by `{newer}`"));
        }
        let permitted = judged
            .reviews
            .last()
            .filter(|_| judged.state == State::Authorized)
            .ok_or_else(|| {
                format!(
                    "`{item}` is {}, and only an authorized measure is sent",
                    judged.state.word()
                )
            })?;
        match starts {
            Some(who) if who.kind == Kind::Person => {}
            _ => {
                return Err(
                    "a measure is started by a person who shows a token of their own".into(),
                )
            }
        }
        let since =
            DateTime::parse_from_rfc3339(&permitted.at).map(|at| now.signed_duration_since(at));
        if since.is_ok_and(|age| age > HOLDS) {
            return Err(format!(
                "the permission for `{item}` is older than {} hours; propose the action again",
                HOLDS.num_hours()
            ));
        }
        if judged
            .item
            .facts
            .get("due")
            .is_some_and(|due| item::is_past(due, now))
        {
            return Err(format!("the time that `{item}` has in `due` is over"));
        }
        if eyes(permitted.who.as_ref(), starts) != Eyes::Two {
            return Err("the one who authorized a measure does not start it".into());
        }
        if let Some(last) = self.last_order(item).filter(|s| !s.stage().may_repeat()) {
            return Err(format!(
                "`{item}` was sent as `{}` and that is {}; ask the system for its state first",
                last.order.id,
                last.stage().told()[0]
            ));
        }
        // The same measure under another action would be a second try that nobody called one.
        if let Some(other) = self.same_open(&wanted) {
            let (id, item) = (&other.order.id, &other.order.item);
            return Err(format!("the same was sent as `{id}` for `{item}`, which is still open; finish that one first"));
        }
        Ok(wanted)
    }

    /// An order that did, or may yet do, the same to the same device.
    pub fn same_open(&self, wanted: &Wanted) -> Option<&Sent> {
        let same = |s: &&Sent| {
            let other = self.item(&s.order.item).ok()?;
            let its = Wanted::of(&other.item.facts).ok()??;
            (self.holds(s) && its.same_as(wanted)).then_some(())
        };
        self.orders.iter().find(|s| same(s).is_some())
    }

    /// Whether an order still holds back the same measure. A person ends that who closed its action and showed how the
    /// device stands.
    fn holds(&self, sent: &Sent) -> bool {
        let stands = |i: &Judged| i.state == State::Authorized;
        !sent.stage().may_repeat() && self.item(&sent.order.item).is_ok_and(stands)
    }

    /// An order of which nobody knows yet what came of it. Without the case nobody would know that either.
    pub fn in_the_dark(&self) -> Option<&Sent> {
        let dark = |s: &&Sent| s.stage() != Stage::Confirmed && self.holds(s);
        self.orders.iter().find(dark)
    }

    pub(crate) fn order_to_add(
        &self,
        mut new: Order,
        starts: Option<&Who>,
    ) -> Result<Order, String> {
        filled(&[("by", &new.by), ("why", &new.why)])?;
        self.permits(&new.item, starts, Utc::now())?;
        new.id = next("o", self.orders.iter().map(|s| &s.order.id));
        // It names nobody and no reason, because the operators of the system read it.
        new.mark = format!("weapon {} {} {}", self.id, new.id, &self.head[..16]);
        Ok(new)
    }

    pub(crate) fn told_to_add(&self, new: Told) -> Result<Told, String> {
        filled(&[("why", &new.why)])?;
        let sent = self.order(&new.order)?;
        let stage = sent.stage();
        // A system that gave it an id did get it, whatever it says later.
        let lost = new.stage == Stage::Absent && sent.remote().is_some();
        if lost || !stage.leads_to(new.stage) {
            let (is, to) = (stage.word(), new.stage.word());
            return Err(format!("`{}` is {is} and cannot become {to}", new.order));
        }
        if let Some(answer) = &new.answer {
            self.artifact(answer)?;
        }
        Ok(new)
    }

    /// How many actions stand where, and whether any is still open.
    pub fn is_open(judged: &Judged) -> bool {
        let course = item::kind(&judged.item.kind).map_or(Course::Statement, |k| k.course);
        let on = |to: &State| judged.state.leads_to(*to, course);
        judged.state != State::Undecided && State::ALL.iter().any(on)
    }
}
