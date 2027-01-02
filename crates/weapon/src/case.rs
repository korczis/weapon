//! `weapon case`: the operations on cases, as a person types them. Each line becomes the input of one
//! operation, so what may be done is judged where it is judged for every other caller.

use std::path::{Path, PathBuf};

use base64::Engine;
use clap::Subcommand;
use serde_json::{json, Map, Value};

#[derive(Subcommand, Debug)]
pub enum Case {
    /// The cases on this machine and the services they can follow.
    List,
    /// Open a case for a question of a client.
    Open {
        /// A short name of the case.
        title: String,
        /// The question that the client wants answered.
        #[arg(long)]
        question: String,
        /// Whose case it is.
        #[arg(long)]
        client: String,
        /// What may be looked at; the report shows it.
        #[arg(long, default_value = "")]
        scope: String,
        /// The service whose steps the case follows, from `weapon case list`.
        #[arg(long)]
        service: Option<String>,
        /// A constructed example; every report says so.
        #[arg(long)]
        synthetic: bool,
        /// After how many days the client wants it deleted. weapon says when it is due and deletes
        /// nothing by itself.
        #[arg(long)]
        keep_days: Option<u32>,
    },
    /// What a case holds and what it lacks.
    Show {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// overview, artifacts, statements, runs, timeline, custody or orders.
        #[arg(default_value = "overview")]
        view: String,
        /// How many entries to skip: `next` of the page before.
        #[arg(long, default_value_t = 0)]
        offset: usize,
    },
    /// Hand a file over to a case. The original stays where it is.
    Add {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// The file to copy into the case.
        file: PathBuf,
        /// Who or what it comes from.
        #[arg(long)]
        source: String,
        /// Such as text/plain or message/rfc822.
        #[arg(long, default_value = "application/octet-stream")]
        media: String,
        /// When it was taken there, as a date or a time with its zone.
        #[arg(long)]
        acquired: Option<String>,
    },
    /// Take an image, an export or a recording over from the intake folder, with what is known of how it came to be.
    Take {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// The plain name of the file in the folder that `intake` of the configuration names; of an image in
        /// parts, the first.
        name: String,
        /// How it came to be: physical_image, logical_export, snapshot, live_collection or handed_over.
        #[arg(long)]
        kind: String,
        /// Who or what it comes from.
        #[arg(long)]
        source: String,
        /// Who says all this. weapon does not verify the name.
        #[arg(long)]
        by: String,
        /// When it was made there, as a date or a time with its zone.
        #[arg(long)]
        acquired: Option<String>,
        /// What was copied and what was not.
        #[arg(long)]
        range: Option<String>,
        /// Which parts could not be read, or that there were none.
        #[arg(long)]
        read_errors: Option<String>,
        /// How the source was kept from being changed, or that it was not.
        #[arg(long)]
        write_protection: Option<String>,
        /// Whether the source changed meanwhile.
        #[arg(long)]
        consistency: Option<String>,
        /// The MD5 or SHA-256 of the content, if it came another way than the file.
        #[arg(long, requires = "reference_from")]
        reference: Option<String>,
        /// Which way it came, such as a signed protocol.
        #[arg(long, requires = "reference")]
        reference_from: Option<String>,
    },
    /// Make a working copy outside the case: of a file as it is, or of the content of an image that was verified.
    Copy {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// The id of the artifact, such as a1; of an image, that of its acquisition.
        artifact: String,
        /// Who wants the copy. The name is a claim; whoever shows a token of their own is noted beside it.
        #[arg(long)]
        by: String,
        /// The reason.
        #[arg(long)]
        why: String,
    },
    /// Print an artifact line by line, each with the place to cite.
    Text {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// The id of the artifact, such as a1.
        artifact: String,
        /// How many lines to skip: `next` of the page before.
        #[arg(long, default_value_t = 0)]
        offset: usize,
    },
    /// Read a mail, a table, an audit export, a document, a picture, an image or a recording into new artifacts.
    Read {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// The id of the artifact, such as a1.
        artifact: String,
        /// mail, table, entra, m365, google-workspace, okta, github, cloudtrail, azure-activity or
        /// google-cloud, or the name of one of the programs that read, such as pdf, image or recording.
        reader: String,
        /// How many events also become statements for the timeline.
        #[arg(long, default_value_t = 0)]
        events: usize,
    },
    /// Keep that a source was asked and how it answered, also when it did not.
    Source {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// Who or what was asked, such as a register.
        source: String,
        /// What it was asked for.
        asked: String,
        /// found, nothing_found, partial, unavailable, denied, invalid_input, limit_exceeded, cancelled,
        /// contract_failed, dependency_missing or not_verified_live.
        outcome: String,
        /// When it was asked, as a date or a time with its zone.
        #[arg(long)]
        at: String,
        /// Who asked. weapon does not verify the name.
        #[arg(long)]
        by: String,
        /// The artifact that holds the answer; several times.
        #[arg(long = "answer")]
        answers: Vec<String>,
        /// What the answer leaves out.
        #[arg(long, default_value = "")]
        limits: String,
    },
    /// Add a statement, such as a claim, an event, a finding or a decision.
    State {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// observation, event, entity, relation, claim, hypothesis, requirement, assessment,
        /// finding, question, recommendation, decision or action.
        kind: String,
        /// The statement itself.
        text: String,
        /// Who states it. weapon does not verify the name.
        #[arg(long)]
        by: String,
        /// A fact of this kind of statement, as name=value; several times.
        #[arg(long = "fact", value_parser = pair)]
        facts: Vec<(String, String)>,
        /// A place that supports it, such as a1#L4; several times.
        #[arg(long)]
        supports: Vec<String>,
        /// A place that speaks against it, such as a1#L4; several times.
        #[arg(long)]
        contradicts: Vec<String>,
        /// The statement that this one corrects.
        #[arg(long)]
        replaces: Option<String>,
    },
    /// Judge a statement, or move an action on.
    Review {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// The id of the statement or action, such as c1 or m1.
        item: String,
        /// confirmed, undecided or rejected; for an action reviewed, authorized, performed, verified,
        /// unverified, failed, rejected or cancelled.
        to: String,
        /// Who reviews. The name is a claim; whoever shows a token of their own is noted beside it.
        #[arg(long)]
        by: String,
        /// The reason.
        #[arg(long)]
        why: String,
        /// A place that supports the judgement, such as a1#L4; several times.
        #[arg(long)]
        supports: Vec<String>,
    },
    /// Write the report. Without `--to` it is printed.
    Report {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// en or cs.
        #[arg(long, default_value = "en")]
        language: String,
        /// Keep it in the case too.
        #[arg(long)]
        keep: bool,
        /// A new folder that gets the report and its manifest.
        #[arg(long)]
        to: Option<PathBuf>,
    },
    /// Run a call or a lookup for a case and keep its whole answer there.
    Gather {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// call or lookup.
        operation: String,
        /// The input of that operation, as JSON.
        input: String,
    },
    /// Enter what happened to the material of a case.
    Handle {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// verified, copied, handed_over, receipt_confirmed, retention_changed or copy_disposed.
        act: String,
        /// Who did it. The name is a claim; whoever shows a token of their own is noted beside it.
        #[arg(long)]
        by: String,
        /// The reason.
        #[arg(long)]
        why: String,
        /// An artifact it was about; several times. None means the whole case.
        #[arg(long = "artifact")]
        artifacts: Vec<String>,
        /// Who got it, for `handed_over`.
        #[arg(long)]
        to: Option<String>,
        /// When it was done, as a date or a time with its zone, if that was not now.
        #[arg(long)]
        at: Option<String>,
        /// The handover that is confirmed.
        #[arg(long)]
        of: Option<String>,
        /// After how many days since its opening the case is to be deleted, for `retention_changed`.
        #[arg(long)]
        keep_days: Option<u32>,
    },
    /// Have the witnesses of the configuration sign how far a case stands.
    Witness {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// One of them only.
        #[arg(long, conflicts_with = "signed")]
        name: Option<String>,
        /// Instead of asking: a text that somebody signed, with its signature beside it in FILE.sig.
        #[arg(long)]
        signed: Option<PathBuf>,
    },
    /// Write a case to a folder that a recipient verifies without weapon.
    Export {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// Who exports. The name is a claim; whoever shows a token of their own is noted beside it.
        #[arg(long)]
        by: String,
        /// The reason.
        #[arg(long)]
        why: String,
        /// An artifact that is named and not contained, as a1=reason; several times.
        #[arg(long = "leave-out", value_parser = pair)]
        leave_out: Vec<(String, String)>,
    },
    /// Send an authorized measure to the management system: cut a device off, connect it again, or end one process.
    Measure {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// The authorized action with a `measure`, such as m1.
        action: String,
        /// The name of the device once more, as the action has it.
        #[arg(long)]
        device: String,
        /// Who starts it: a person who shows a token of their own in WEAPON_TOKEN, and not the one who authorized it.
        #[arg(long)]
        by: String,
        /// The reason to do it now.
        #[arg(long)]
        why: String,
    },
    /// Ask the management system what became of a measure, and keep its answer in the case.
    MeasureState {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// What `weapon case measure` answered, such as o1.
        order: String,
    },
    /// Delete a case with all it holds, for good.
    Forget {
        /// The id of the case, from `weapon case list`.
        case: String,
        /// Its title, so that no wrong one is deleted.
        #[arg(long)]
        title: String,
    },
}

fn pair(text: &str) -> Result<(String, String), String> {
    let parts = text.split_once('=').ok_or("write name=value")?;
    Ok((parts.0.into(), parts.1.into()))
}

impl Case {
    /// The operation and its input.
    pub fn asked(self) -> Result<(&'static str, Value), String> {
        Ok(match self {
            Self::List => ("cases", json!({})),
            Self::Open {
                title,
                question,
                client,
                scope,
                service,
                synthetic,
                keep_days,
            } => (
                "open_case",
                json!({ "title": title, "question": question, "client": client, "scope": scope, "service": service,
                    "synthetic": synthetic, "keep_days": keep_days }),
            ),
            Self::Show { case, view, offset } => (
                "case",
                json!({ "case": case, "view": view, "offset": offset }),
            ),
            Self::Add {
                case,
                file,
                source,
                media,
                acquired,
            } => {
                let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
                let coded = base64::engine::general_purpose::STANDARD.encode(bytes);
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                let input = json!({ "case": case, "name": name, "media": media, "source": source,
                    "acquired": acquired, "base64": coded });
                ("add_evidence", input)
            }
            Self::Take {
                case,
                name,
                kind,
                source,
                by,
                acquired,
                range,
                read_errors,
                write_protection,
                consistency,
                reference,
                reference_from,
            } => (
                "take_over",
                json!({ "case": case, "name": name, "kind": kind, "source": source, "by": by, "acquired": acquired,
                    "range": range, "read_errors": read_errors, "write_protection": write_protection,
                    "consistency": consistency, "reference": reference, "reference_from": reference_from }),
            ),
            Self::Copy {
                case,
                artifact,
                by,
                why,
            } => (
                "working_copy",
                json!({ "case": case, "artifact": artifact, "by": by, "why": why }),
            ),
            Self::Text {
                case,
                artifact,
                offset,
            } => (
                "evidence",
                json!({ "case": case, "artifact": artifact, "offset": offset }),
            ),
            Self::Read {
                case,
                artifact,
                reader,
                events,
            } => (
                "read_evidence",
                json!({ "case": case, "artifact": artifact, "reader": reader, "events": events }),
            ),
            Self::Source {
                case,
                source,
                asked,
                outcome,
                at,
                by,
                answers,
                limits,
            } => (
                "source",
                json!({ "case": case, "source": source, "asked": asked, "outcome": outcome, "at": at, "by": by,
                    "answers": answers, "limits": limits }),
            ),
            Self::State {
                case,
                kind,
                text,
                by,
                facts,
                supports,
                contradicts,
                replaces,
            } => {
                let facts: Map<_, _> = facts.into_iter().map(|(k, v)| (k, json!(v))).collect();
                let input = json!({ "case": case, "kind": kind, "text": text, "by": by, "facts": facts,
                    "supports": supports, "contradicts": contradicts, "replaces": replaces });
                ("state", input)
            }
            Self::Review {
                case,
                item,
                to,
                by,
                why,
                supports,
            } => (
                "review",
                json!({ "case": case, "item": item, "to": to, "by": by, "why": why, "supports": supports }),
            ),
            Self::Report {
                case,
                language,
                keep,
                ..
            } => (
                "report",
                json!({ "case": case, "language": language, "keep": keep }),
            ),
            Self::Gather {
                case,
                operation,
                input,
            } => {
                let input: Value =
                    serde_json::from_str(&input).map_err(|e| format!("the input: {e}"))?;
                (
                    "gather",
                    json!({ "case": case, "operation": operation, "input": input }),
                )
            }
            Self::Handle {
                case,
                act,
                by,
                why,
                artifacts,
                to,
                at,
                of,
                keep_days,
            } => (
                "handle",
                json!({ "case": case, "act": act, "by": by, "why": why, "artifacts": artifacts, "to": to, "at": at,
                    "of": of, "keep_days": keep_days }),
            ),
            Self::Witness { case, name, signed } => {
                let (statement, signature) = crate::case::signed(signed)?;
                (
                    "witness",
                    json!({ "case": case, "witness": name, "statement": statement, "signature": signature }),
                )
            }
            Self::Export {
                case,
                by,
                why,
                leave_out,
            } => {
                let out = leave_out.into_iter();
                let out: Vec<_> = out
                    .map(|(id, why)| json!({ "artifact": id, "why": why }))
                    .collect();
                (
                    "export_case",
                    json!({ "case": case, "by": by, "why": why, "leave_out": out }),
                )
            }
            Self::Measure {
                case,
                action,
                device,
                by,
                why,
            } => (
                "measure",
                json!({ "case": case, "action": action, "device": device, "by": by, "why": why }),
            ),
            Self::MeasureState { case, order } => {
                ("measure_state", json!({ "case": case, "order": order }))
            }
            Self::Forget { case, title } => {
                ("forget_case", json!({ "case": case, "title": title }))
            }
        })
    }
}

/// Put a report into a folder of its own. One that is there already is somebody's, and nothing is put into it.
pub fn export(told: &Value, to: &Path) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{}: {e}", to.display());
    std::fs::create_dir(to).map_err(failed)?;
    let text = told["text"].as_str().unwrap_or_default();
    std::fs::write(to.join("report.md"), text).map_err(failed)?;
    std::fs::write(
        to.join("manifest.json"),
        format!("{:#}\n", told["manifest"]),
    )
    .map_err(failed)
}

/// A text that somebody signed and its signature, which lies beside it in FILE.sig.
pub fn signed(file: Option<PathBuf>) -> Result<(Option<String>, Option<String>), String> {
    let read = |path: PathBuf| {
        std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))
    };
    let Some(file) = file else {
        return Ok((None, None));
    };
    let mut beside = file.clone().into_os_string();
    beside.push(".sig");
    let signature = read(beside.into())?;
    Ok((Some(read(file)?), Some(signature)))
}
