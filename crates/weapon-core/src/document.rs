//! How a program such as Tesseract reads an artifact of a case. This crate starts no program: `weapon` puts
//! in who does, as for the passive programs ([`crate::lookup`]), and the same number bounds both.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use serde_json::json;
use weapon_cases::document::{Beside, Document, Said, Went};
use weapon_cases::intake::Raw;
use weapon_cases::read::Read;

use crate::audit::{Audit, Ending, Start};
use crate::operations::Desk;

/// One document for one program.
pub struct Reading<'a> {
    pub document: &'static Document,
    pub bytes: &'a [u8],
    /// Where it runs, when it gets a copy of a file and no bytes.
    pub folder: Option<&'a Path>,
    /// What gets its output, when that is the content of an image and not an answer.
    pub into: Option<&'a Mutex<Raw>>,
    pub audit: &'a Audit,
    /// Set when nobody waits for the answer any more.
    pub gone: &'a AtomicBool,
}

pub type ReadWith = Arc<dyn Fn(&Reading) -> Said + Send + Sync>;

/// What is read, and how. The last two are those of [`Reading`].
pub(crate) struct Place<'a> {
    pub case: &'a str,
    pub artifact: &'a str,
    pub folder: Option<&'a Path>,
    pub into: Option<&'a Mutex<Raw>>,
}

/// What a program made of an artifact, with what the run has to say of it.
pub(crate) struct Answered {
    pub read: Read,
    pub version: String,
    pub code: Option<i32>,
}

impl Desk<'_> {
    /// The operation has asked for the modes, and a program needs no other.
    pub(crate) fn read_with(
        &self,
        document: &'static Document,
        place: Place,
        bytes: &[u8],
        beside: &Beside,
    ) -> Result<Answered, String> {
        // Of a file the first bytes were looked at before it was copied.
        let refused = document.refuses(bytes).filter(|_| place.folder.is_none());
        if let Some(read) = refused {
            let version = "not started".into();
            return Ok(Answered {
                read,
                version,
                code: None,
            });
        }
        let asks = &self.cfg.asks;
        let (with, _room) = asks.reader(self.cfg.lookups)?;
        let Place {
            case,
            artifact,
            folder,
            into,
        } = place;
        let detail = json!({ "plan": { "tool": document.program }, "reader": document.id, "case": case, "artifact": artifact });
        let begun = self.audit.begin(Start::Arsenal, self.caller, detail);
        let begun = begun.map_err(|e| {
            format!("nothing was read, because the audit log cannot be written: {e}")
        })?;
        let mut said = with(&Reading {
            document,
            bytes,
            folder,
            into,
            audit: &self.audit,
            gone: &self.gone,
        });
        // Where the copy lay is nobody's business, and it is gone when this is read.
        if let Some(folder) = folder {
            let own = format!("{}/", folder.display());
            let without = |text: &str| text.replace(&own, "");
            said.out = without(&String::from_utf8_lossy(&said.out)).into();
            said.err = without(&said.err);
        }
        let (how, code) = match said.went {
            Went::Ended(code) => (
                Ending::told(&json!({ "event": "exited", "code": code })),
                code,
            ),
            Went::Missing(_) => (Ending::failed("it is not installed"), None),
            Went::NotStarted(_) => (Ending::failed("it did not start"), None),
            Went::TooLong => (Ending::failed("stopped, its time is over"), None),
            Went::TooMuch => (Ending::failed("stopped, it said too much"), None),
            Went::NotKept(_) => (Ending::failed("stopped, its output was not kept"), None),
            Went::Left => (Ending::failed("stopped, nobody waited"), None),
        };
        begun.end(how);
        Ok(Answered {
            read: document.read(&said, beside),
            version: said.version,
            code,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::Value;

    use super::*;
    use crate::lookup::Lookups;
    use crate::Config;

    fn desk_for(name: &str, went: Went) -> (Config, PathBuf) {
        let dir = std::env::temp_dir().join(format!("weapon-doc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut cfg = Config {
            audit_log: dir.join("audit.jsonl"),
            ..Config::default()
        };
        cfg.modes.orchestrate = true;
        cfg.asks = Lookups::default().reading(Arc::new(move |asked| Said {
            version: "9".into(),
            went: went.clone(),
            out: asked.bytes.to_vec(),
            err: String::new(),
        }));
        (cfg, dir)
    }

    fn ask(cfg: &Config, name: &str, args: Value) -> Result<Value, String> {
        desk(cfg).run(name, args)
    }

    fn desk(cfg: &Config) -> Desk<'_> {
        Desk {
            cfg,
            audit: Audit::new(&cfg.audit_log),
            caller: "test",
            gone: Arc::default(),
            until: None,
        }
    }

    fn case(cfg: &Config, media: &str, text: &str) -> String {
        let new = json!({ "title": "Constructed", "question": "What does it say?", "client": "Nobody", "synthetic": true });
        let case = ask(cfg, "open_case", new).unwrap()["case"]
            .as_str()
            .unwrap()
            .to_string();
        let given = json!({ "case": case, "name": "given", "media": media, "source": "made for a test", "text": text });
        ask(cfg, "add_evidence", given).unwrap();
        case
    }

    #[test]
    fn a_program_reads_an_artifact_and_the_case_says_which_and_how() {
        let (cfg, dir) = desk_for("reads", Went::Ended(Some(0)));
        let case = case(&cfg, "application/pdf", "%PDF-one\u{c}two\u{c}");
        let asked = json!({ "case": case, "artifact": "a1", "reader": "pdf" });
        let told = ask(&cfg, "read_evidence", asked).unwrap();
        assert_eq!(
            (&told["outcome"], &told["made"][0]["id"]),
            (&json!("found"), &json!("a2"))
        );
        let shown = ask(&cfg, "evidence", json!({ "case": case, "artifact": "a2" })).unwrap();
        assert_eq!(shown["made_by"]["tool"], "pdftotext -layout -enc UTF-8 - -");
        assert_eq!(shown["made_by"]["version"], "9");
        let log = std::fs::read_to_string(&cfg.audit_log).unwrap();
        assert!(log.contains("\"arsenal.run\"") && log.contains("\"tool\":\"pdftotext\""));
        assert!(!log.contains("PDF-one"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nothing_starts_without_the_mode_the_room_or_the_right_bytes() {
        let (mut cfg, dir) = desk_for("gate", Went::Ended(Some(0)));
        let case = case(&cfg, "text/plain", "/etc/passwd");
        let asked = |reader: &str| json!({ "case": case, "artifact": "a1", "reader": reader });
        let told = ask(&cfg, "read_evidence", asked("ocr")).unwrap();
        assert_eq!(
            (&told["outcome"], &told["made"]),
            (&json!("invalid_input"), &json!([]))
        );
        cfg.lookups = 0;
        let why = ask(&cfg, "read_evidence", asked("html")).unwrap_err();
        assert!(why.contains("`lookups` is 0"), "{why}");
        cfg.lookups = 1;
        cfg.modes.orchestrate = false;
        let why = ask(&cfg, "read_evidence", asked("html")).unwrap_err();
        assert!(why.contains("orchestrate mode is disabled"), "{why}");
        cfg.modes.orchestrate = true;
        cfg.asks = Lookups::default();
        // A reader of weapon's own needs no program.
        ask(&cfg, "read_evidence", asked("table")).unwrap();
        let why = ask(&cfg, "read_evidence", asked("html")).unwrap_err();
        assert!(why.contains("runs no programs"), "{why}");
        let log = std::fs::read_to_string(&cfg.audit_log).unwrap();
        assert!(!log.contains("\"arsenal.run\""), "{log}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nothing_starts_that_the_log_cannot_name() {
        let (cfg, dir) = desk_for("unlogged", Went::Ended(Some(0)));
        std::fs::create_dir(&cfg.audit_log).unwrap();
        let desk = desk(&cfg);
        let html = weapon_cases::document::get("html").unwrap();
        let place = Place {
            case: "c",
            artifact: "a1",
            folder: None,
            into: None,
        };
        let why = desk
            .read_with(html, place, b"<p>", &Beside::default())
            .err()
            .unwrap();
        assert!(why.contains("nothing was read"), "{why}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn how_a_program_failed_stands_in_the_case_and_in_the_log() {
        for (n, (went, outcome, why)) in [
            (Went::Ended(Some(3)), "contract_failed", "\"exit\":3"),
            (
                Went::Missing("none".into()),
                "dependency_missing",
                "it is not installed",
            ),
            (
                Went::NotStarted("none".into()),
                "unavailable",
                "it did not start",
            ),
            (Went::TooLong, "limit_exceeded", "its time is over"),
            (Went::TooMuch, "limit_exceeded", "it said too much"),
            (
                Went::NotKept("none".into()),
                "limit_exceeded",
                "its output was not kept",
            ),
            (Went::Left, "cancelled", "nobody waited"),
        ]
        .into_iter()
        .enumerate()
        {
            let (cfg, dir) = desk_for(&format!("fails{n}"), went);
            let case = case(&cfg, "text/html", "<p>one");
            let asked = json!({ "case": case, "artifact": "a1", "reader": "html" });
            let told = ask(&cfg, "read_evidence", asked).unwrap();
            assert_eq!(
                (&told["outcome"], &told["made"]),
                (&json!(outcome), &json!([]))
            );
            let log = std::fs::read_to_string(&cfg.audit_log).unwrap();
            assert!(log.contains(why), "{log}");
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}
