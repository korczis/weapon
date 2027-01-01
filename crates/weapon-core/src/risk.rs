//! The operator's word on the danger of single capabilities, and how danger goes along dependencies.
//!
//! [`crate::signs`] finds what a text shows. Here the configuration raises or lowers it, by one
//! identifier at a time and with a reason. Modelled in `lean/Weapon/Danger.lean`.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::capability::{Capability, CapabilityKind, Danger};
use crate::definition::is_hash;

/// What the configuration says of one capability, under `[danger."<id>"]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub level: Danger,
    /// The reason, for people. Callers see it and the log keeps it, so it holds no secret.
    pub why: String,
    /// The definition that the reason was written for, as `manifest` tells it. A lower level holds
    /// for that one alone, so without it a rule only raises.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// What the configuration says of danger, under `[danger]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dangers {
    /// The level of all that starts code of the workspace which weapon does not read: medium, as
    /// without this line, or high.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread_code: Option<Danger>,
    /// One capability each, by its identifier.
    #[serde(flatten)]
    pub rules: BTreeMap<String, Rule>,
}

impl Dangers {
    pub fn whole(&self) -> Result<(), String> {
        if self.unread_code == Some(Danger::Low) {
            return Err(
                "[danger]: `unread_code` is \"medium\" or \"high\"; what nobody read is not low"
                    .into(),
            );
        }
        let one = |(id, rule): (&String, &Rule)| {
            rule.whole()
                .map_err(|why| format!("[danger.\"{id}\"]: {why}"))
        };
        self.rules.iter().try_for_each(one)
    }
}

/// The reason of the one rule for all that starts unread code.
const ALL_CODE: &str = "`unread_code` in `[danger]` is \"high\"";

impl Rule {
    /// Refuses a rule without a reason, or with a hash that can match nothing.
    pub fn whole(&self) -> Result<(), String> {
        if self.why.trim().is_empty() {
            return Err("`why` is empty; write the reason for the level".into());
        }
        match &self.sha256 {
            Some(hash) if !is_hash(hash) => {
                Err("`sha256` is no SHA-256 in 64 small hexadecimal digits".into())
            }
            _ => Ok(()),
        }
    }

    /// Whether the rule holds for a capability of this danger. A higher level always does. A lower one
    /// needs the definition it was written for, read whole, and never opens a native plugin, whose
    /// library runs inside weapon.
    fn holds(&self, cap: &Capability) -> bool {
        let read = cap.definition.as_ref().filter(|d| d.unread.is_empty());
        let same = read.is_some_and(|d| self.sha256.as_ref() == Some(&d.sha256));
        self.level >= cap.danger || (same && cap.kind != CapabilityKind::Plugin)
    }
}

/// The name of a level, as JSON has it.
fn word(level: Danger) -> &'static str {
    match level {
        Danger::Low => "low",
        Danger::Medium => "medium",
        Danger::High => "high",
    }
}

/// Settle the danger of what was just read. First counts the rule for all that starts unread code. A
/// recipe is high when it leads to one that the configuration marks high; then the rule for a
/// capability itself counts, in both directions.
pub fn settle(caps: &mut [Capability], dangers: &Dangers) {
    if dangers.unread_code == Some(Danger::High) {
        let raised = |c: &&mut Capability| c.danger < Danger::High && !c.unread_code.is_empty();
        for cap in caps.iter_mut().filter(raised) {
            cap.danger = Danger::High;
            cap.why.insert(0, ALL_CODE.into());
            cap.ruled = Some(ALL_CODE.into());
        }
    }
    let rules = &dangers.rules;
    if rules.is_empty() {
        return;
    }
    let raised = caps
        .iter()
        .filter(|c| rules.get(&c.id).is_some_and(|r| r.level == Danger::High));
    let raised: HashSet<_> = raised.map(|c| (c.source.clone(), c.name.clone())).collect();
    for cap in caps {
        let leads = cap.definition.iter().flat_map(|d| &d.leads);
        let raised = |name: &&String| raised.contains(&(cap.source.clone(), (*name).clone()));
        let through: Vec<_> = leads
            .filter(raised)
            .map(|name| format!("through `{name}`, which the configuration marks high"))
            .collect();
        if !through.is_empty() {
            if cap.danger < Danger::High {
                cap.why.clear();
            }
            cap.danger = Danger::High;
            cap.why.extend(through);
        }
        let Some(rule) = rules.get(&cap.id) else {
            continue;
        };
        let holds = rule.holds(cap);
        let whole = cap.definition.as_ref().is_some_and(|d| d.unread.is_empty());
        let told = match (holds, cap.kind) {
            (true, _) => format!("the configuration says {}: {}", word(rule.level), rule.why),
            (_, CapabilityKind::Plugin) => {
                "the configuration cannot lower the danger of a native plugin".into()
            }
            _ if !whole => "the configuration cannot lower what was not read whole".into(),
            _ if rule.sha256.is_none() => {
                "the configuration lowers this danger without the `sha256` that it is meant for"
                    .into()
            }
            _ => {
                "the configuration lowers the danger of another definition, not of this one".into()
            }
        };
        cap.why.insert(0, told);
        if holds {
            cap.danger = rule.level;
            cap.ruled = Some(rule.why.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::{hash, Definition};
    use Danger::{High, Low, Medium};

    fn cap(name: &str, danger: Danger, leads: &[&str]) -> Capability {
        let definition = Definition {
            leads: leads.iter().map(|l| l.to_string()).collect(),
            ..Definition::file(name.as_bytes())
        };
        Capability {
            id: format!("id-{name}"),
            kind: CapabilityKind::JustRecipe,
            name: name.into(),
            description: String::new(),
            says: None,
            source: "/x/justfile".into(),
            module: None,
            tags: vec![],
            danger,
            why: vec!["found".into()],
            definition: Some(definition),
            unread_code: vec![],
            ruled: None,
            invocation: None,
        }
    }

    fn rule(level: Danger, sha256: Option<&str>) -> Rule {
        let (why, sha256) = ("my reason".into(), sha256.map(String::from));
        Rule { level, why, sha256 }
    }

    fn settled(mut caps: Vec<Capability>, rules: &[(&str, Rule)]) -> Vec<Capability> {
        let rules = rules.iter().map(|(id, r)| (id.to_string(), r.clone()));
        let rules = rules.collect();
        settle(
            &mut caps,
            &Dangers {
                unread_code: None,
                rules,
            },
        );
        caps
    }

    #[test]
    fn the_configuration_sets_the_danger_in_both_directions_with_its_reason() {
        for (found, level) in [(Medium, High), (High, Medium), (High, Low), (Low, Low)] {
            let own = hash("a");
            let all = settled(
                vec![cap("a", found, &[])],
                &[("id-a", rule(level, Some(&own)))],
            );
            assert_eq!(all[0].danger, level);
            let wanted = format!("the configuration says {}: my reason", word(level));
            assert_eq!(all[0].why, [wanted, "found".into()]);
            assert_eq!(all[0].ruled.as_deref(), Some("my reason"));
        }
        let all = settled(vec![cap("a", High, &[])], &[("id-b", rule(Low, None))]);
        assert_eq!((all[0].danger, all[0].why.len()), (High, 1));
    }

    #[test]
    fn a_lower_level_holds_only_for_the_definition_it_was_written_for() {
        for (sha, found, level, wanted) in [
            (hash("a"), High, Medium, Medium),
            (hash("b"), High, Medium, High),
            // A higher level is kept whatever the capability became.
            (hash("b"), Medium, High, High),
        ] {
            let bare = settled(vec![cap("a", found, &[])], &[("id-a", rule(level, None))]);
            assert_eq!(bare[0].danger, found.max(level));
            assert_eq!(
                bare[0].why[0].contains("without the `sha256`"),
                level < found
            );
            let mut part = cap("a", found, &[]);
            part.definition.as_mut().unwrap().unread = vec!["x".into()];
            let part = settled(vec![part], &[("id-a", rule(level, Some(&hash("a"))))]);
            assert_eq!(part[0].danger, found.max(level));
            assert_eq!(part[0].why[0].contains("not read whole"), level < found);
            let rules = [("id-a", rule(level, Some(&sha)))];
            let all = settled(vec![cap("a", found, &[])], &rules);
            assert_eq!(all[0].danger, wanted);
            assert_eq!(all[0].ruled.is_some(), wanted == level);
            assert_eq!(
                all[0].why[0].contains("another definition"),
                wanted != level
            );
        }
    }

    #[test]
    fn no_rule_lowers_a_native_plugin() {
        let mut plugin = cap("a", High, &[]);
        plugin.kind = CapabilityKind::Plugin;
        let all = settled(vec![plugin], &[("id-a", rule(Low, None))]);
        assert_eq!((all[0].danger, &all[0].ruled), (High, &None));
        assert!(all[0].why[0].contains("cannot lower"));
    }

    #[test]
    fn what_leads_to_one_that_was_raised_is_high_unless_its_own_rule_says_otherwise() {
        let caps = || {
            vec![
                cap("a", Medium, &["b"]),
                cap("b", Medium, &[]),
                cap("c", High, &["b"]),
            ]
        };
        let raise = ("id-b", rule(High, None));
        let all = settled(caps(), std::slice::from_ref(&raise));
        assert_eq!(all.iter().map(|c| c.danger).collect::<Vec<_>>(), [High; 3]);
        assert_eq!(
            all[0].why,
            ["through `b`, which the configuration marks high"]
        );
        assert_eq!(all[2].why.len(), 2);
        let own = hash("a");
        let all = settled(caps(), &[raise, ("id-a", rule(Medium, Some(&own)))]);
        assert_eq!(all[0].danger, Medium);
        // A recipe of the same name in another file is another one.
        let mut far = caps();
        far[1].source = "/y/justfile".into();
        assert_eq!(
            settled(far, &[("id-b", rule(High, None))])[0].danger,
            Medium
        );
    }

    #[test]
    fn one_rule_raises_all_that_starts_unread_code() {
        let mut coded = cap("a", Medium, &[]);
        coded.unread_code = vec!["cargo test".into()];
        let all = |level, rules: &[(&str, Rule)]| {
            let mut caps = vec![coded.clone(), cap("b", Medium, &[])];
            let rules = rules.iter().map(|(id, r)| (id.to_string(), r.clone()));
            let (unread_code, rules) = (level, rules.collect());
            settle(&mut caps, &Dangers { unread_code, rules });
            caps
        };
        for level in [None, Some(Medium)] {
            assert_eq!(
                all(level, &[]).iter().map(|c| c.danger).collect::<Vec<_>>(),
                [Medium; 2]
            );
        }
        let raised = all(Some(High), &[]);
        assert_eq!((raised[0].danger, raised[1].danger), (High, Medium));
        assert_eq!(
            (raised[0].why[0].as_str(), raised[0].ruled.as_deref()),
            (ALL_CODE, Some(ALL_CODE))
        );
        // The rule for one alone still opens it, for its definition.
        let own = hash("a");
        let opened = all(Some(High), &[("id-a", rule(Medium, Some(&own)))]);
        assert_eq!(opened[0].danger, Medium);
        assert_eq!(
            all(Some(High), &[("id-a", rule(Medium, None))])[0].danger,
            High
        );
        let read = |text: &str| toml::from_str::<Dangers>(text).map_err(|e| e.to_string());
        let both = read("unread_code = \"high\"\n[a-b]\nlevel = \"high\"\nwhy = \"x\"\n").unwrap();
        assert_eq!(
            (both.unread_code, both.rules.len(), both.whole()),
            (Some(High), 1, Ok(()))
        );
        assert!(read("unread_code = \"low\"")
            .unwrap()
            .whole()
            .unwrap_err()
            .contains("not low"));
        assert!(read("unread_cod = \"high\"").is_err());
        assert!(read("[a]\nlevel = \"high\"\nwhy = \"\"\n")
            .unwrap()
            .whole()
            .unwrap_err()
            .contains("[danger.\"a\"]"));
    }

    #[test]
    fn a_rule_needs_a_reason_and_a_hash_that_can_match() {
        assert_eq!(rule(Low, Some(&hash("a"))).whole(), Ok(()));
        assert!(rule(Low, Some("abc"))
            .whole()
            .unwrap_err()
            .contains("sha256"));
        let bare = Rule {
            why: " ".into(),
            ..rule(High, None)
        };
        assert!(bare.whole().unwrap_err().contains("why"));
    }
}
