//! Images and recordings from the intake folder to a working copy, through every door. The programs of the first
//! tests are stand-ins that answer with what the real ones were recorded saying
//! (`crates/weapon-cases/tests/images`). The last test asks the real ones and runs in `scripts/neighbours.sh`.
//! Every image and recording is constructed.

mod common;

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Once;
use std::time::{Duration, Instant};

use common::Weapon;
use serde_json::{json, Value};

const MAGIC: &[u8] = b"EVF\x09\x0d\x0a\xff\x00";
const CONTENT: &str = "the content of a constructed image\n";

/// The programs find out from the image how they have to answer.
const HOW: &str = "how=$(LC_ALL=C grep -a -o 'how=[a-z]*' image.E01)\n";

fn hash(bytes: &[u8]) -> String {
    weapon_cases::journal::hash(bytes)
}

fn recorded(name: &str) -> String {
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("../weapon-cases/tests/images");
    std::fs::read_to_string(own.join(name)).unwrap()
}

fn constructed(name: &str) -> PathBuf {
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/documents");
    own.join(name)
}

/// Put the stand-ins first on the PATH of this process, which weapon gets from it.
fn stand_ins() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let dir = std::env::temp_dir().join(format!("weapon-images-bin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let known = "19d75d38ba5e7ede94346c85de25785ac0f00d1ea743a5ed22699a43f9841354";
        let whole = recorded("whole.txt").replace(known, &hash(CONTENT.as_bytes()));
        for (name, text) in [
            ("content", CONTENT.to_string()),
            ("whole.txt", whole),
            ("damaged.txt", recorded("damaged.txt")),
            ("cut.txt", recorded("cut.txt")),
            ("none.txt", recorded("none.txt")),
            ("296.txt", recorded("recording-lossy.txt")),
            ("176.txt", recorded("recording-plain.txt")),
            ("156.txt", recorded("recording-cut.txt")),
            ("156.err", recorded("recording-cut.err.txt")),
        ] {
            std::fs::write(dir.join(name), text).unwrap();
        }
        let d = dir.display();
        for (name, script) in [
            ("ewfverify", format!(
                "{HOW}case $how in\n\
                 how=damaged) sed \"s#image.E01#$(pwd)/image.E01#\" '{d}/damaged.txt'; exit 1;;\n\
                 how=cut) cat '{d}/cut.txt'; exit 1;;\n\
                 how=none) cat '{d}/none.txt' >&2; exit 1;;\n\
                 *) cat '{d}/whole.txt';; esac"
            )),
            ("ewfexport", format!(
                "{HOW}case $how in\n\
                 how=short) head -c 9 '{d}/content'; printf 'ewfexport: SUCCESS\\n';;\n\
                 how=killed) head -c 9 '{d}/content'; kill -KILL $$;;\n\
                 how=slow) head -c 9 '{d}/content'; exec sleep 60;;\n\
                 *) cat '{d}/content'; printf 'ewfexport: SUCCESS\\n';; esac"
            )),
            ("capinfos", format!(
                "n=$(($(wc -c < recording)))\n[ \"$TZ\" = UTC ] || exit 3\ncat \"{d}/$n.txt\" || exit 2\n\
                 [ ! -f \"{d}/$n.err\" ] || {{ cat \"{d}/$n.err\" >&2; exit 1; }}"
            )),
        ] {
            let version = format!("case $1 in -V|--version) echo '{name} 20140817'; exit 0;; esac");
            let file = dir.join(name);
            std::fs::write(&file, format!("#!/bin/sh\n{version}\n{script}\n")).unwrap();
            std::fs::set_permissions(&file, PermissionsExt::from_mode(0o755)).unwrap();
        }
        let path = std::env::var("PATH").unwrap();
        std::env::set_var("PATH", format!("{d}:{path}"));
    });
}

fn image(how: &str, end: &str) -> Vec<u8> {
    let mut last = vec![0; 76];
    last[..4].copy_from_slice(end.as_bytes());
    [MAGIC, b"how=", how.as_bytes(), b"\n", &last].concat()
}

struct Place {
    weapon: Weapon,
    case: String,
}

impl Drop for Place {
    fn drop(&mut self) {
        // A server that is killed does not say which of its lines ran.
        self.weapon.stop();
        let _ = std::fs::remove_dir_all(&self.weapon.dir);
    }
}

fn place(name: &str) -> Place {
    let dir = std::env::temp_dir().join(format!("weapon-taken-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for folder in ["tree/inside", "intake"] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
    }
    let config = format!(
        "audit_log = 'audit.jsonl'\nroot = 'tree'\nintake = 'intake'\nbind = '{}'\nlocal_token = 'local'\n",
        common::ANY
    );
    std::fs::write(dir.join("weapon.toml"), config).unwrap();
    let weapon = Weapon::serve(dir.canonicalize().unwrap());
    let new = json!({ "title": "Constructed", "question": "What is on it?", "client": "Nobody", "synthetic": true });
    let case = weapon.http("open_case", &new).unwrap()["case"]
        .as_str()
        .unwrap()
        .into();
    Place { weapon, case }
}

impl Place {
    fn put(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.weapon.dir.join("intake").join(name), bytes).unwrap();
    }

    fn take(&self, name: &str, more: Value) -> Result<Value, String> {
        let mut input = json!({ "case": self.case, "name": name, "kind": "handed_over", "source": "the client", "by": "ann" });
        let all = more.as_object().unwrap().clone();
        input.as_object_mut().unwrap().extend(all);
        self.weapon.http("take_over", &input)
    }

    fn read(&self, artifact: &Value, reader: &str) -> Value {
        let input = json!({ "case": self.case, "artifact": artifact, "reader": reader });
        self.weapon.http("read_evidence", &input).unwrap()
    }

    fn copy(&self, artifact: &Value) -> Result<Value, String> {
        let input = json!({ "case": self.case, "artifact": artifact, "by": "ann", "why": "to look for a mail" });
        self.weapon.http("working_copy", &input)
    }

    /// What a made artifact says, as JSON.
    fn told(&self, read: &Value) -> Value {
        let input = json!({ "case": self.case, "artifact": read["made"][0]["id"] });
        let shown = self.weapon.http("evidence", &input).unwrap();
        let lines = shown["shown"].as_array().unwrap().iter();
        let text: Vec<_> = lines
            .map(|l| l["untrusted_text"].as_str().unwrap())
            .collect();
        serde_json::from_str(&text.join("\n")).unwrap()
    }

    fn view(&self, view: &str) -> Vec<Value> {
        let shown = self
            .weapon
            .http("case", &json!({ "case": self.case, "view": view }))
            .unwrap();
        shown["shown"].as_array().unwrap().clone()
    }

    /// The folders of the copies, those without a name among them.
    fn copies(&self) -> usize {
        let all = std::fs::read_dir(self.weapon.dir.join("audit.jsonl.copies"));
        all.into_iter().flatten().count()
    }
}

#[test]
fn an_image_is_taken_over_verified_and_copied_through_every_door() {
    stand_ins();
    let place = place("doors");
    place.put("disk.E01", &image("whole", "next"));
    place.put("disk.E02", &image("whole", "done"));
    let case = place.case.as_str();
    let (range, from) = ("sectors 0 to 7", "a signed protocol");
    let hash = hash(CONTENT.as_bytes());
    let input = json!({ "case": case, "name": "disk.E01", "kind": "physical_image", "source": "the client", "by": "ann",
        "range": range, "read_errors": "none", "write_protection": "a write blocker", "reference": hash, "reference_from": from });
    let words = [
        "case",
        "take",
        case,
        "disk.E01",
        "--kind",
        "physical_image",
        "--source",
        "the client",
        "--by",
        "ann",
        "--range",
        range,
        "--read-errors",
        "none",
        "--write-protection",
        "a write blocker",
        "--reference",
        &hash,
        "--reference-from",
        from,
    ];
    for taken in place.weapon.everywhere("take_over", &input, &words) {
        let taken = taken.unwrap();
        assert_eq!(
            (&taken["kind"], &taken["complete"]),
            (&json!("physical_image"), &json!(true)),
            "{taken}"
        );
        assert_eq!(taken["untold"], json!(["consistency"]));
        assert_eq!(taken["reference"], "not_compared");
        assert!(taken["admits"]["cs"]
            .as_str()
            .unwrap()
            .contains("nečitelném"));
        let files: Vec<_> = taken["segments"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| &s["artifact"])
            .collect();
        assert_eq!(files, ["a1", "a2"]);
    }
    let input = json!({ "case": case, "artifact": "a3", "reader": "image" });
    for read in place.weapon.everywhere(
        "read_evidence",
        &input,
        &["case", "read", case, "a3", "image"],
    ) {
        let read = read.unwrap();
        assert_eq!(
            (&read["outcome"], &read["made"][1]["name"]),
            (&json!("found"), &json!("ewfverify.txt")),
            "{read}"
        );
        let told = place.told(&read);
        assert_eq!(
            (&told["verdict"], &told["reference"]),
            (&json!("whole"), &json!("yes"))
        );
        assert_eq!(told["reference_from"], from);
    }
    let why = "to look for a mail";
    let input = json!({ "case": case, "artifact": "a3", "by": "ann", "why": why });
    let words = ["case", "copy", case, "a3", "--by", "ann", "--why", why];
    for copy in place.weapon.everywhere("working_copy", &input, &words) {
        let copy = copy.unwrap();
        assert_eq!(copy["outcome"], "found", "{copy}");
        assert_eq!(
            copy["files"],
            json!([{ "name": "disk.raw", "sha256": hash, "bytes": CONTENT.len() }])
        );
        let file = Path::new(copy["folder"].as_str().unwrap()).join("disk.raw");
        assert_eq!(std::fs::read_to_string(file).unwrap(), CONTENT);
    }
    // weapon entered the copies itself, and the case says which files the programs got.
    let copied: Vec<_> = place
        .view("custody")
        .into_iter()
        .filter(|s| s["what"] == "copied")
        .collect();
    assert_eq!(copied.len(), 4);
    assert_eq!(copied[0]["handling"]["artifacts"], json!(["a3"]));
    let runs = place.view("runs");
    assert_eq!(runs.len(), 8);
    assert!(
        runs.iter()
            .all(|r| r["inputs"] == json!(["a3", "a1", "a2"])),
        "{runs:?}"
    );
    assert_eq!(place.copies(), 4);
    // The log holds neither the name of the file nor who said what.
    let log = std::fs::read_to_string(place.weapon.dir.join("audit.jsonl")).unwrap();
    assert!(!log.contains("disk.E01") && !log.contains(range) && !log.contains(from));
    for (language, all) in [
        (
            "en",
            [
                "image of a whole medium, as told by ann",
                "consistency: nobody said",
                "unreadable sector",
            ],
        ),
        (
            "cs",
            [
                "obraz celého média, jak uvádí ann",
                "konzistence: nikdo neuvedl",
                "nečitelném",
            ],
        ),
    ] {
        let report = place
            .weapon
            .http("report", &json!({ "case": case, "language": language }));
        let report = report.unwrap().to_string();
        assert!(all.iter().all(|one| report.contains(one)), "{report}");
    }
    let gone = json!({ "case": case, "title": "Constructed" });
    let gone = place.weapon.http("forget_case", &gone).unwrap();
    assert_eq!(gone["copies_left"].as_array().unwrap().len(), 4);
}

#[test]
fn what_is_wrong_with_an_image_is_told_apart_and_no_copy_is_made_of_it() {
    stand_ins();
    let place = place("wrong");
    for (how, outcome, verdict, says) in [
        (
            "damaged",
            "partial",
            "damaged",
            "not what the image was made with",
        ),
        (
            "cut",
            "partial",
            "cut_short",
            "end of the image is not there",
        ),
        ("none", "invalid_input", "no_image", "could not open it"),
    ] {
        place.put("disk.E01", &image(how, "done"));
        let taken = place.take("disk.E01", json!({})).unwrap();
        let why = place.copy(&taken["id"]).unwrap_err();
        assert!(why.contains("verify the image first"), "{why}");
        let read = place.read(&taken["id"], "image");
        assert_eq!(read["outcome"], outcome, "{read}");
        assert!(read["limits"].as_str().unwrap().contains(says), "{read}");
        assert_eq!(place.told(&read)["verdict"], verdict);
        let why = place.copy(&taken["id"]).unwrap_err();
        assert!(why.contains("not found whole"), "{why}");
    }
    // Where the copy lay does not stand in what is kept.
    let shown = place.view("artifacts");
    let words = shown.iter().find(|a| a["name"] == "ewfverify.txt").unwrap();
    let words = place
        .weapon
        .http(
            "evidence",
            &json!({ "case": place.case, "artifact": words["id"] }),
        )
        .unwrap();
    assert!(
        words.to_string().contains("segment file(s): image.E01"),
        "{words}"
    );

    // A whole image that is another one than the hash was made of.
    place.put("disk.E01", &image("whole", "done"));
    let other = json!({ "reference": "a".repeat(64), "reference_from": "a letter" });
    let taken = place.take("disk.E01", other).unwrap();
    let read = place.read(&taken["id"], "image");
    assert_eq!(place.told(&read)["reference"], "no");
    assert!(place
        .copy(&taken["id"])
        .unwrap_err()
        .contains("came another way"));
    // And one without such a hash only agrees with itself.
    let taken = place.take("disk.E01", json!({})).unwrap();
    let read = place.read(&taken["id"], "image");
    assert!(read["limits"]
        .as_str()
        .unwrap()
        .starts_with("The image agrees with itself."));
    assert_eq!(place.copies(), 0);
}

#[test]
fn a_segment_that_is_not_there_is_named() {
    stand_ins();
    let place = place("segments");
    place.put("disk.E01", &image("whole", "next"));
    place.put("disk.E03", &image("whole", "next"));
    // Another image, and a program whose name ends as a segment could.
    place.put("other.E02", &image("whole", "done"));
    place.put("disk.EXE", b"MZ");
    let taken = place.take("disk.E01", json!({})).unwrap();
    assert_eq!(
        (&taken["complete"], &taken["missing"]),
        (&json!(false), &json!(["disk.E02", "disk.E04"]))
    );
    let read = place.read(&taken["id"], "image");
    assert_eq!(
        (&read["outcome"], &read["made"]),
        (&json!("invalid_input"), &json!([]))
    );
    let why = read["limits"].as_str().unwrap();
    assert!(
        why.contains("disk.E02, disk.E04 is missing") && why.contains("not started"),
        "{why}"
    );
    assert!(place.copy(&taken["id"]).unwrap_err().contains("is missing"));
    let report = place
        .weapon
        .http("report", &json!({ "case": place.case }))
        .unwrap();
    assert!(
        report.to_string().contains("missing: disk.E02, disk.E04"),
        "{report}"
    );
    let why = place.take("disk.E03", json!({})).unwrap_err();
    assert!(
        why.contains("segment 3") && why.contains("`disk.E01`"),
        "{why}"
    );
    // One that was handed over by itself tells it as well, by its first segment.
    let coded = json!({ "case": place.case, "name": "given.E01", "media": "application/octet-stream", "source": "the client",
        "base64": "RVZGCQ0K/wBob3c9d2hvbGUK" });
    let coded = place.weapon.http("add_evidence", &coded).unwrap();
    assert_eq!(place.read(&coded["id"], "image")["outcome"], "found");
    let first = place.read(&json!("a1"), "image");
    assert!(
        first["limits"]
            .as_str()
            .unwrap()
            .contains("the segment after `disk.E01`"),
        "{first}"
    );
}

#[test]
fn no_part_of_a_copy_is_ever_told_as_the_whole() {
    stand_ins();
    let place = place("partial");
    for (how, outcome) in [("short", "contract_failed"), ("killed", "contract_failed")] {
        place.put("disk.E01", &image(how, "done"));
        let taken = place.take("disk.E01", json!({})).unwrap();
        assert_eq!(place.read(&taken["id"], "image")["outcome"], "found");
        let copy = place.copy(&taken["id"]).unwrap();
        assert_eq!(copy["outcome"], outcome, "{how}: {copy}");
        assert_eq!(
            (&copy["folder"], &copy["files"], &copy["id"]),
            (&json!(null), &json!([]), &json!(null))
        );
        assert_eq!(place.copies(), 0);
    }
    // Somebody asks for it and goes away while the program writes.
    place.put("disk.E01", &image("slow", "done"));
    let taken = place.take("disk.E01", json!({})).unwrap();
    place.read(&taken["id"], "image");
    let input = json!({ "case": place.case, "artifact": taken["id"], "by": "ann", "why": "w" });
    let asked = ureq::post(&format!("{}/working_copy", place.weapon.url));
    let asked = asked
        .set("authorization", "Bearer local")
        .timeout(Duration::from_secs(3));
    assert!(asked.send_json(input).is_err());
    let until = Instant::now() + Duration::from_secs(30);
    let ended =
        || place.view("runs").last().unwrap()["outcome"] == "cancelled" && place.copies() == 0;
    while !ended() {
        assert!(Instant::now() < until, "{:?}", place.view("runs").last());
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!place.view("custody").iter().any(|s| s["what"] == "copied"));
}

#[test]
fn a_recording_is_read_on_a_copy_and_says_what_it_lost() {
    stand_ins();
    let place = place("recording");
    for (file, outcome, packets, says) in [
        ("lossy.pcapng", "partial", 2, "9 packets were lost"),
        (
            "plain.pcap",
            "found",
            2,
            "does not tell whether packets were lost",
        ),
        (
            "cut.pcap",
            "partial",
            1,
            "cut short in the middle of a packet",
        ),
    ] {
        place.put(file, &std::fs::read(constructed(file)).unwrap());
        let live = json!({ "kind": "live_collection", "range": "the interface of a constructed network", "consistency": "one minute" });
        let taken = place.take(file, live).unwrap();
        let read = place.read(&taken["id"], "recording");
        assert_eq!(read["outcome"], outcome, "{read}");
        assert!(read["limits"].as_str().unwrap().contains(says), "{read}");
        let told = place.told(&read);
        assert_eq!(told["packets"], packets);
        assert!(
            told["first"]
                .as_str()
                .unwrap()
                .starts_with("2026-01-01T00:0"),
            "{told}"
        );
        assert_eq!(told["lost"].is_null(), file != "lossy.pcapng");
        // The copy for a program of one's own is the file as the case keeps it.
        let copy = place.copy(&taken["id"]).unwrap();
        assert_eq!(copy["files"][0]["sha256"], taken["segments"][0]["sha256"]);
        let copied = Path::new(copy["folder"].as_str().unwrap()).join(file);
        assert_eq!(
            std::fs::read(copied).unwrap(),
            std::fs::read(constructed(file)).unwrap()
        );
    }
    let odd = place.take("lossy.pcapng", json!({})).unwrap();
    let why = place.read(&odd["id"], "image");
    assert!(
        why["limits"].as_str().unwrap().contains("not started"),
        "{why}"
    );
    // A name from outside leads to no other folder.
    let given = json!({ "case": place.case, "name": "../../out", "media": "text/plain", "source": "s", "text": "x" });
    let given = place.weapon.http("add_evidence", &given).unwrap();
    let copy = place.copy(&given["id"]).unwrap();
    assert_eq!(
        copy["files"][0]["name"],
        format!("{}.bin", given["id"].as_str().unwrap())
    );
}

#[test]
fn nothing_is_taken_that_was_not_put_there_for_it() {
    stand_ins();
    let place = place("refused");
    place.put("disk.raw", b"a constructed disk");
    std::os::unix::fs::symlink(
        place.weapon.dir.join("weapon.toml"),
        place.weapon.dir.join("intake/link"),
    )
    .unwrap();
    for (name, more, why) in [
        ("../weapon.toml", json!({}), "plain name"),
        ("link", json!({}), "`link` in the intake folder"),
        ("none", json!({}), "No such file"),
        (
            "disk.raw",
            json!({ "kind": "physical_image" }),
            "has to say `range`",
        ),
        ("disk.raw", json!({ "kind": "copy" }), "unknown variant"),
        (
            "disk.raw",
            json!({ "reference": "abc", "reference_from": "x" }),
            "MD5 or a SHA-256",
        ),
        (
            "disk.raw",
            json!({ "reference": "a".repeat(64) }),
            "the way it came",
        ),
        (
            "disk.raw",
            json!({ "reference_from": "x" }),
            "belongs to a `reference`",
        ),
        ("disk.raw", json!({ "source": " " }), "`source` is empty"),
    ] {
        let told = place.take(name, more).unwrap_err();
        assert!(told.contains(why), "{name}: {told}");
    }
    assert!(place.view("artifacts").is_empty());
    let same = json!({ "reference": hash(b"a constructed disk"), "reference_from": "a letter" });
    assert_eq!(place.take("disk.raw", same).unwrap()["reference"], "yes");
    for (by, why) in [(" ", "w"), ("ann", "")] {
        let input = json!({ "case": place.case, "artifact": "a1", "by": by, "why": why });
        assert!(place
            .weapon
            .http("working_copy", &input)
            .unwrap_err()
            .contains("is empty"));
    }

    // Without the setting there is no folder, and one in the examined tree may hold anybody's files.
    let config = place.weapon.dir.join("other.toml");
    for (intake, why) in [
        ("", "names no folder"),
        ("intake = 'none'\n", "No such file"),
        ("intake = 'tree/inside'\n", "a tree that weapon examines"),
    ] {
        std::fs::write(
            &config,
            format!("audit_log = 'audit.jsonl'\nroot = 'tree'\n{intake}"),
        )
        .unwrap();
        let mut command = Weapon::command(&config);
        command.args([
            "case",
            "take",
            &place.case,
            "disk.raw",
            "--kind",
            "handed_over",
            "--source",
            "s",
            "--by",
            "ann",
        ]);
        let out = command.output().unwrap();
        let told = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(!out.status.success() && told.contains(why), "{told}");
    }
}

#[test]
fn what_is_too_large_to_be_held_is_shown_by_what_is_known_of_it() {
    let place = place("large");
    // It has a length and no content, so it takes no room here.
    let file = std::fs::File::create(place.weapon.dir.join("intake/large.raw")).unwrap();
    let bytes = weapon_cases::store::MOST_BYTES + 1;
    file.set_len(bytes).unwrap();
    let taken = place.take("large.raw", json!({})).unwrap();
    let input = json!({ "case": place.case, "artifact": taken["segments"][0]["artifact"] });
    let shown = place.weapon.http("evidence", &input).unwrap();
    assert_eq!(shown["artifact"]["bytes"], bytes, "{shown}");
    assert_eq!(
        (&shown["is_text"], &shown["lines"]),
        (&json!(false), &json!(0))
    );
}

/// An image of a constructed disk in the format of EnCase, as the real program writes it.
fn acquired(dir: &Path, name: &str, disk: &[u8], segment: u64) {
    let mut made = Command::new("ewfacquirestream");
    made.args([
        "-q",
        "-t",
        name,
        "-C",
        "constructed",
        "-D",
        "d",
        "-E",
        "1",
        "-e",
        "nobody",
        "-N",
        "n",
        "-c",
        "none",
    ]);
    made.args(["-S", &segment.to_string()]).current_dir(dir);
    made.stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut made = made.spawn().unwrap();
    made.stdin.take().unwrap().write_all(disk).unwrap();
    assert!(made.wait().unwrap().success());
}

#[test]
#[ignore = "it asks the real ewfverify, ewfexport, ewfacquirestream and capinfos"]
fn the_real_programs_verify_copy_and_measure_what_the_test_made() {
    let place = place("real");
    let intake = place.weapon.dir.join("intake");
    let mut n = 1u32;
    let disk: Vec<u8> = (0..4 << 20)
        .map(|_| {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (n >> 24) as u8
        })
        .collect();
    acquired(&intake, "one", &disk, 1 << 30);
    acquired(&intake, "parts", &disk, 1_500_000);
    let of = json!({ "reference": hash(&disk), "reference_from": "the test" });
    for (name, files) in [("one.E01", 1), ("parts.E01", 3)] {
        let taken = place.take(name, of.clone()).unwrap();
        assert_eq!(
            (
                &taken["complete"],
                taken["segments"].as_array().unwrap().len()
            ),
            (&json!(true), files),
            "{taken}"
        );
        let read = place.read(&taken["id"], "image");
        assert_eq!(read["outcome"], "found", "{read}");
        let told = place.told(&read);
        assert_eq!(
            (&told["verdict"], &told["reference"]),
            (&json!("whole"), &json!("yes")),
            "{told}"
        );
        let copy = place.copy(&taken["id"]).unwrap();
        assert_eq!(copy["files"][0]["sha256"], hash(&disk), "{copy}");
        let file = Path::new(copy["folder"].as_str().unwrap())
            .join(copy["files"][0]["name"].as_str().unwrap());
        assert!(std::fs::read(file).unwrap() == disk);
    }
    // The same image with one byte changed, cut in its middle, without a part, and a disk that is no image.
    let whole = std::fs::read(intake.join("one.E01")).unwrap();
    let mut changed = whole.clone();
    changed[whole.len() / 2] ^= 1;
    place.put("changed.E01", &changed);
    place.put("cut.E01", &whole[..whole.len() / 2]);
    place.put("odd.E01", &[MAGIC, &[7; 4096]].concat());
    for (name, outcome, verdict) in [
        ("changed.E01", "partial", "damaged"),
        ("cut.E01", "partial", "cut_short"),
        ("odd.E01", "invalid_input", "no_image"),
    ] {
        let taken = place.take(name, json!({})).unwrap();
        let read = place.read(&taken["id"], "image");
        assert_eq!(read["outcome"], outcome, "{name}: {read}");
        let told = place.told(&read);
        assert_eq!(told["verdict"], verdict, "{name}: {told}");
        assert_eq!(
            told["damaged_sectors"].as_array().unwrap().is_empty(),
            verdict == "no_image"
        );
        assert!(place.copy(&taken["id"]).is_err());
    }
    for (gone, missing) in [("parts.E03", "parts.E03"), ("parts.E02", "parts.E02")] {
        std::fs::remove_file(intake.join(gone)).unwrap();
        let taken = place.take("parts.E01", json!({})).unwrap();
        assert_eq!(taken["missing"][0], missing, "{taken}");
    }
    for (file, outcome, packets) in [
        ("lossy.pcapng", "partial", 2),
        ("plain.pcap", "found", 2),
        ("cut.pcap", "partial", 1),
    ] {
        place.put(file, &std::fs::read(constructed(file)).unwrap());
        let taken = place.take(file, json!({})).unwrap();
        let read = place.read(&taken["id"], "recording");
        assert_eq!(read["outcome"], outcome, "{read}");
        let told = place.told(&read);
        assert_eq!(
            (&told["packets"], &told["last"]),
            (&json!(packets), &json!("2026-01-01T00:01:00.000000Z")),
            "{told}"
        );
    }
}
