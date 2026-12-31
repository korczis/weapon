//! The readers that are programs. The first test needs none of them. The others ask the real ones, so they
//! run in `scripts/neighbours.sh`, where a missing one is an error. All documents are constructed.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn constructed(name: &str) -> PathBuf {
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/documents");
    own.join(name)
}

impl Place {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("weapon-docs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("weapon.toml"), "audit_log = 'audit.jsonl'\n").unwrap();
        Self(dir)
    }

    fn weapon(&self, path: &str, args: &[&str]) -> Value {
        let mut command = Command::new(env!("CARGO_BIN_EXE_weapon"));
        command.arg("--config").arg(self.0.join("weapon.toml"));
        command.arg("--root").arg(&self.0).current_dir(&self.0);
        let out = command.args(args).env("PATH", path).output().unwrap();
        let why = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{args:?}: {why}");
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn case(&self) -> String {
        let made = [
            "case",
            "open",
            "Constructed",
            "--question",
            "What does it cost?",
        ];
        let made = [&made[..], &["--client", "Nobody", "--synthetic"]].concat();
        self.weapon("", &made)["case"].as_str().unwrap().into()
    }

    /// Hand a file over and read it. The answer, with the text of what was made of it.
    fn read(&self, path: &str, case: &str, file: &str, reader: &str) -> (Value, String) {
        let file = constructed(file);
        let add = [
            "case",
            "add",
            case,
            file.to_str().unwrap(),
            "--source",
            "made for a test",
        ];
        let added = self.weapon(path, &add);
        let artifact = added["id"].as_str().unwrap();
        let told = self.weapon(path, &["case", "read", case, artifact, reader]);
        let text = match told["made"][0]["id"].as_str() {
            None => String::new(),
            Some(made) => {
                let shown = self.weapon(path, &["case", "text", case, made]);
                let lines = shown["shown"].as_array().unwrap().iter();
                let lines = lines.map(|l| l["untrusted_text"].as_str().unwrap());
                lines.collect::<Vec<_>>().join("\n")
            }
        };
        (told, text)
    }
}

#[test]
fn a_reader_whose_program_is_not_there_says_so_and_keeps_that_in_the_case() {
    let place = Place::new("none");
    let case = place.case();
    let (told, _) = place.read("/no/such/folder", &case, "constructed.pdf", "pdf");
    assert_eq!(told["outcome"], "dependency_missing", "{told}");
    assert_eq!(told["made"], json!([]));
    assert!(told["limits"].as_str().unwrap().contains("pdftotext"));
    let providers = place.weapon("/no/such/folder", &["providers"]);
    let all = providers["providers"].as_array().unwrap();
    let one = all.iter().find(|p| p["name"] == "pdftotext").unwrap();
    assert_eq!(one["installed"]["is"], false);
    assert!(
        one["failed"]["why"]
            .as_str()
            .unwrap()
            .contains("not installed"),
        "{one}"
    );
}

#[test]
#[ignore = "it asks the real ExifTool, pdftotext, Tesseract and Pandoc"]
fn the_real_programs_read_the_constructed_documents() {
    let path = std::env::var("PATH").unwrap();
    let place = Place::new("real");
    let case = place.case();
    let price = "The price is 100 EUR";
    for (file, reader, outcome) in [
        ("constructed.pdf", "pdf", "partial"),
        ("constructed.png", "ocr", "found"),
        ("constructed.docx", "docx", "found"),
        ("constructed.odt", "odt", "found"),
    ] {
        let (told, text) = place.read(&path, &case, file, reader);
        assert_eq!(told["outcome"], outcome, "{file}: {told}");
        assert!(text.contains(price), "{file}: {text}");
    }
    // The second page has a line and no text.
    let (pdf, _) = place.read(&path, &case, "constructed.pdf", "pdf");
    assert!(pdf["limits"]
        .as_str()
        .unwrap()
        .starts_with("1 of 2 pages have no text (2);"));
    assert_eq!(
        pdf["made"][0]["again"], true,
        "the same answer is one artifact"
    );
    let (_, facts) = place.read(&path, &case, "constructed.pdf", "metadata");
    assert!(facts.contains("\"PDF:Author\": \"Nobody\""), "{facts}");
    assert!(!facts.contains("FileModifyDate"), "{facts}");
    let shown = place.weapon(&path, &["case", "show", &case, "runs"]);
    let told = shown.to_string();
    assert!(told.contains("pdftotext -layout"), "{told}");
}

#[test]
#[ignore = "it asks the real Tesseract and Pandoc"]
fn a_document_opens_no_file_of_this_machine() {
    let path = std::env::var("PATH").unwrap();
    let place = Place::new("opens");
    let case = place.case();
    let secret = place.0.join("secret.txt");
    std::fs::write(&secret, "nobody may read this").unwrap();
    let secret = secret.display();
    for (name, text, reader, outcome) in [
        ("list.png", format!("{secret}\n"), "ocr", "invalid_input"),
        (
            "page.html",
            format!("<p>seen</p><iframe src=\"{secret}\"></iframe><img src=\"file://{secret}\">"),
            "html",
            "found",
        ),
    ] {
        let file = place.0.join(name);
        std::fs::write(&file, text).unwrap();
        let (told, text) = place.read(&path, &case, file.to_str().unwrap(), reader);
        assert_eq!(told["outcome"], outcome, "{told}");
        assert!(!text.contains("nobody may read"), "{text}");
    }
}
