//! `weapon manifest`, `weapon drift` and `weapon invoke --expect` as an operator uses them: what a tree
//! offers is kept, compared later, and a definition that changed in between is not run.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{json, Value};

fn weapon(dir: &Path, words: &[&str]) -> Output {
    let mut weapon = Command::new(env!("CARGO_BIN_EXE_weapon"));
    weapon.arg("--config").arg(dir.join("weapon.toml"));
    weapon.arg("--root").arg(dir.join("tree")).args(words);
    weapon.env_remove("WEAPON_ELEVATED").current_dir(dir);
    weapon.output().unwrap()
}

fn answer(out: &Output) -> Value {
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn refusal(out: &Output) -> String {
    assert!(!out.status.success() && out.stdout.is_empty());
    String::from_utf8(out.stderr.clone()).unwrap()
}

/// The last line but for the ends, which say how it went on.
fn last(dir: &Path) -> Value {
    let log = std::fs::read_to_string(dir.join("audit.jsonl")).unwrap();
    let lines = log
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap());
    let mut asked = lines.filter(|l| l["action"] != "end");
    asked.next_back().unwrap()
}

/// A folder with a configuration and a tree of a justfile and a script.
fn place(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("weapon-{name}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("tree/scripts")).unwrap();
    let config = "audit_log = \"audit.jsonl\"\n";
    std::fs::write(dir.join("weapon.toml"), config).unwrap();
    let recipes = "hi:\n\t@echo hi\ndeploy:\n\tgit push\n";
    std::fs::write(dir.join("tree/justfile"), recipes).unwrap();
    std::fs::write(dir.join("tree/scripts/say.sh"), "echo said\n").unwrap();
    dir
}

/// The four changes that the paper of the clean room found by hand, on the real program.
#[test]
fn a_kept_manifest_tells_what_came_went_and_changed() {
    let dir = place("drift");
    let first = weapon(&dir, &["manifest"]);
    let kept = answer(&first);
    assert_eq!(
        weapon(&dir, &["manifest"]).stdout,
        first.stdout,
        "the same bytes"
    );
    assert_eq!(kept["capabilities"].as_array().unwrap().len(), 3);
    let before = dir.join("before.json");
    std::fs::write(&before, &first.stdout).unwrap();
    let before = before.to_str().unwrap();
    assert_eq!(answer(&weapon(&dir, &["drift", before]))["drifted"], false);

    let recipes = "hi name='you':\n\t@echo hi\ndeploy:\n\tgit push\nnew:\n\ttrue\n";
    std::fs::write(dir.join("tree/justfile"), recipes).unwrap();
    std::fs::remove_file(dir.join("tree/scripts/say.sh")).unwrap();
    let told = answer(&weapon(&dir, &["drift", before]));
    assert_eq!(told["drifted"], true);
    assert_eq!(told["added"][0]["id"], "local-root-just-new");
    assert_eq!(told["removed"][0]["id"], "local-say-sh");
    assert_eq!(told["changed"][0]["id"], "local-root-just-hi");
    let parts = told["changed"][0]["changed"].to_string();
    assert!(parts.contains("parameters"), "{parts}");

    // Two files give the same answer when the tree is gone.
    let after = dir.join("after.json");
    std::fs::write(&after, weapon(&dir, &["manifest"]).stdout).unwrap();
    std::fs::remove_file(dir.join("tree/justfile")).unwrap();
    let after = after.to_str().unwrap();
    assert_eq!(answer(&weapon(&dir, &["drift", before, after])), told);

    std::fs::write(dir.join("bad.json"), "{").unwrap();
    for bad in ["bad.json", "gone.json"] {
        let why = refusal(&weapon(&dir, &["drift", bad]));
        assert!(why.contains(bad), "{why}");
    }
    // Nothing ran and nothing was refused, so the log was never begun.
    assert!(!dir.join("audit.jsonl").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn another_definition_than_the_expected_one_is_not_run() {
    let dir = place("expect");
    let kept = answer(&weapon(&dir, &["manifest"]));
    let all = kept["capabilities"].as_array().unwrap();
    let say = all.iter().find(|c| c["id"] == "local-say-sh").unwrap();
    let hash = say["sha256"].as_str().unwrap();
    let run = ["invoke", "--expect", hash, "local-say-sh"];
    assert_eq!(answer(&weapon(&dir, &run))["stdout"], "said\n");
    assert_eq!(last(&dir)["detail"]["expect"], hash);

    std::fs::write(dir.join("tree/scripts/say.sh"), "echo other\n").unwrap();
    let why = refusal(&weapon(&dir, &run));
    assert!(why.contains("not the one you expect"), "{why}");
    assert_eq!(last(&dir)["action"], "refused");
    let why = refusal(&weapon(
        &dir,
        &["invoke", "--expect", "abc", "local-say-sh"],
    ));
    assert!(why.contains("SHA-256"), "{why}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Your own `just deploy`: closed, with the line that made it so, and opened with a reason.
#[test]
fn a_recipe_with_a_sign_is_closed_until_its_owner_opens_it() {
    let dir = place("deploy");
    let id = "local-root-just-deploy";
    let why = refusal(&weapon(&dir, &["invoke", id]));
    for part in [
        "line 4",
        "git push",
        "WEAPON_ELEVATED=1",
        "[danger.\"local-root-just-deploy\"]",
    ] {
        assert!(why.contains(part), "{part}: {why}");
    }
    assert_eq!(last(&dir)["action"], "refused");
    let rule = |level: &str, why: &str, bound: &str| {
        let text = format!(
            "audit_log = \"audit.jsonl\"\n[danger.\"{id}\"]\nlevel = \"{level}\"\nwhy = \"{why}\"\n{bound}\n"
        );
        std::fs::write(dir.join("weapon.toml"), text).unwrap();
    };
    // The refusal names the whole rule, with the hash of now. Without the hash it lowers nothing.
    let bound = why.split('`').find(|w| w.starts_with("sha256 = ")).unwrap();
    rule("medium", "my own staging", "");
    let bare = refusal(&weapon(&dir, &["invoke", id]));
    assert!(bare.contains("without the `sha256`"), "{bare}");
    rule("medium", "my own staging", bound);
    // The recipe runs now; the tree is no repository, so git itself fails.
    let out = weapon(&dir, &["invoke", id]);
    assert!(
        !out.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let line = last(&dir);
    assert_eq!(line["action"], "invoke");
    assert_eq!(
        line["detail"]["danger"],
        json!({ "level": "medium", "why": "my own staging" })
    );
    rule("medium", " ", bound);
    let why = refusal(&weapon(&dir, &["invoke", id]));
    assert!(why.contains(id) && why.contains("why"), "{why}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Code in a language that weapon does not read is named wherever the capability is, by itself and
/// through a script, and one setting closes all of it.
#[test]
fn code_that_is_not_read_is_named_and_one_rule_closes_it() {
    let dir = place("unread");
    std::fs::write(dir.join("tree/scripts/odd.mjs"), "1\n").unwrap();
    let text = "[ -z \"$NONE\" ] || node odd.mjs\necho said\n";
    std::fs::write(dir.join("tree/scripts/say.sh"), text).unwrap();
    let recipes = "say:\n\tcd scripts && bash say.sh\n";
    std::fs::write(dir.join("tree/justfile"), recipes).unwrap();
    let ids = ["local-odd-mjs", "local-root-just-say", "local-say-sh"];
    let named = json!(["scripts/odd.mjs"]);
    let offered = answer(&weapon(&dir, &["discover"]));
    let kept = answer(&weapon(&dir, &["manifest"]));
    for all in [&offered, &kept["capabilities"]] {
        let all = all.as_array().unwrap();
        for id in ids {
            let one = all.iter().find(|c| c["id"] == id).unwrap();
            assert_eq!(one["danger"], "medium", "{one}");
            assert_eq!(one["unread_code"], named, "{one}");
        }
    }
    assert_eq!(
        answer(&weapon(&dir, &["invoke", "local-say-sh"]))["stdout"],
        "said\n"
    );
    assert_eq!(last(&dir)["detail"]["unread_code"], named);

    let config = "audit_log = \"audit.jsonl\"\n[danger]\nunread_code = \"high\"\n";
    std::fs::write(dir.join("weapon.toml"), config).unwrap();
    for id in ids {
        let why = refusal(&weapon(&dir, &["invoke", id]));
        assert!(why.contains("scripts/odd.mjs"), "{why}");
        assert_eq!(last(&dir)["action"], "refused");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
