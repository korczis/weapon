//! What a newcomer meets first: each mistake here is answered with its cause and with what to do. The
//! built program is asked, and the check that the recipes of this repository make before they start.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A folder of its own with a recipe and a configuration that keeps the log there.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("weapon-first-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::write(dir.join("justfile"), "build:\n\techo built\n").unwrap();
    std::fs::write(dir.join("weapon.toml"), "root = '.'\n").unwrap();
    dir
}

fn weapon(dir: &Path, words: &[&str], vars: &[(&str, &str)]) -> Output {
    let mut weapon = Command::new(env!("CARGO_BIN_EXE_weapon"));
    weapon.args(["--config", "weapon.toml"]).args(words);
    let vars = vars.iter().copied();
    weapon.current_dir(dir).envs(vars).output().unwrap()
}

/// What a refused command says.
fn why(out: Output) -> String {
    assert!(!out.status.success(), "{out:?}");
    String::from_utf8(out.stderr).unwrap()
}

#[test]
fn a_mistake_is_answered_with_what_to_do() {
    let dir = folder("says");
    let empty = dir.join("bin").display().to_string();
    let used = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let used = used.local_addr().unwrap().to_string();
    let run = ["arsenal", "run"];
    let limits = ["--ports", "80", "--rate", "1", "--seconds", "1"];
    let limited = |tool, target| [&run[..], &[tool, target], &limits].concat();
    type Case<'a> = (Vec<&'a str>, Vec<(&'a str, &'a str)>, Vec<&'a str>);
    let cases: Vec<Case> = vec![
        (
            vec!["list"],
            vec![("WEAPON_MAX_DEPTH", "abc")],
            vec!["WEAPON_MAX_DEPTH cannot be read; it takes a whole number"],
        ),
        (
            vec!["list"],
            vec![("WEAPON_ELEVATED", "TRUE")],
            vec!["WEAPON_ELEVATED cannot be read; it takes 1, true, yes or on, in small letters"],
        ),
        (
            vec!["describe", "gone"],
            vec![],
            vec!["unknown capability: gone; `weapon list` shows those there are"],
        ),
        (
            vec!["invoke", "gone"],
            vec![],
            vec!["unknown capability: gone"],
        ),
        (
            vec!["--root", ".", "invoke", "local-root-just-build"],
            vec![("PATH", &empty)],
            vec!["the program `just` is not on PATH; install it, or add its folder to PATH"],
        ),
        (
            vec!["rhai", "gone.rhai"],
            vec![],
            vec!["gone.rhai: No such file"],
        ),
        (
            vec!["serve"],
            vec![("WEAPON_BIND", &used)],
            vec![&used, "in use", "WEAPON_BIND names another address"],
        ),
        (
            vec!["serve"],
            vec![("WEAPON_BIND", "nonsense")],
            vec!["nonsense: ", "WEAPON_BIND names another address"],
        ),
        (
            limited("nmap", "192.0.2.1"),
            vec![],
            vec!["needs elevated mode. To open all that is high for one start, set WEAPON_ELEVATED=1; for every start, write `elevated = true` under `[modes]`"],
        ),
        (
            limited("nmap", "192.0.2.1"),
            vec![("WEAPON_ELEVATED", "1")],
            vec!["no engagement is configured", "copy engagement.example.toml"],
        ),
        (
            limited("whois", "example.com"),
            vec![],
            vec!["`whois` is passive and takes no limits"],
        ),
        (
            [&run[..], &["nap", "192.0.2.1"]].concat(),
            vec![],
            vec!["the arsenal has no `nap`; it has whois, dig,"],
        ),
        (
            [&run[..], &["whois", "example.com", "--plan"]].concat(),
            vec![("PATH", &empty)],
            vec!["`whois` is in no absolute folder of PATH; install it"],
        ),
        (
            vec!["tools", "nobody"],
            vec![],
            vec!["no federated server `nobody`; the configuration, named with --config or WEAPON_CONFIG, has none"],
        ),
    ];
    for (words, vars, wanted) in cases {
        let said = why(weapon(&dir, &words, &vars));
        for part in wanted {
            assert!(said.contains(part), "{words:?}: {said} / {part}");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// A file that opens a mode does not help where a variable closes it, so the refusal names the variable.
#[test]
fn a_mode_that_its_variable_closed_is_refused_with_its_name() {
    let dir = folder("closed");
    let open = "root = '.'\nexec_token = 'exec-token-of-thirty-two-letters'\n[modes]\nexec = true\nelevated = true\n";
    std::fs::write(dir.join("weapon.toml"), open).unwrap();
    std::fs::write(dir.join("justfile"), "send:\n\tgit push\n").unwrap();
    let send = ["invoke", "local-root-just-send"];
    let said = why(weapon(&dir, &send, &[("WEAPON_ELEVATED", "0")]));
    assert!(said.contains("which WEAPON_ELEVATED=0 overrules"), "{said}");
    std::fs::write(dir.join("sh.rhai"), "sh(\"true\")").unwrap();
    let said = why(weapon(&dir, &["rhai", "sh.rhai"], &[("WEAPON_EXEC", "0")]));
    assert!(said.contains("WEAPON_EXEC=0 keeps it closed"), "{said}");
    std::fs::remove_dir_all(dir).unwrap();
}

/// A note of an id, or a rule for it, holds however the folder is named.
#[test]
fn a_folder_gives_the_same_ids_by_either_name() {
    let dir = folder("names");
    let whole = dir.canonicalize().unwrap().display().to_string();
    let ids = [".", &whole].map(|root| {
        let out = weapon(&dir, &["--root", root, "discover"], &[]);
        let all: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let all = all.as_array().unwrap().iter();
        all.map(|c| c["id"].clone()).collect::<Vec<_>>()
    });
    assert_eq!(ids[0], ["local-root-just-build"]);
    assert_eq!(ids[0], ids[1]);
    std::fs::remove_dir_all(dir).unwrap();
}

/// `scripts/need.sh` in a copy of the repository without a built site, with only these programs.
fn need(dir: &Path, words: &[&str]) -> (Option<i32>, String) {
    let mut need = Command::new("/bin/bash");
    need.arg(dir.join("scripts/need.sh")).args(words);
    // `dirname` is the one program it uses itself.
    let path = format!("{}:/usr/bin:/bin", dir.join("bin").display());
    let out = need.env("PATH", path).output().unwrap();
    (out.status.code(), String::from_utf8(out.stderr).unwrap())
}

#[test]
fn a_recipe_says_which_tool_is_missing_and_how_to_get_it() {
    let dir = folder("need");
    std::fs::create_dir_all(dir.join("scripts")).unwrap();
    std::fs::copy(root().join("scripts/need.sh"), dir.join("scripts/need.sh")).unwrap();
    // None of these comes with a system in /usr/bin.
    for (tool, how) in [
        ("cargo-llvm-cov", "run `cargo install cargo-llvm-cov`"),
        (
            "lake",
            "install Lean through https://github.com/leanprover/elan",
        ),
        ("majordomus", "install it from https://majordomus.dev"),
    ] {
        let wanted = format!("`{tool}` is not on PATH; {how}\n");
        assert_eq!(need(&dir, &[tool]), (Some(1), wanted));
        let file = dir.join("bin").join(tool);
        std::fs::write(&file, "").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(need(&dir, &[tool]), (Some(0), String::new()));
    }
    let unbuilt = "the site is not built; run `just site` first\n";
    assert_eq!(need(&dir, &["site"]), (Some(1), unbuilt.into()));
    std::fs::create_dir_all(dir.join("site/public")).unwrap();
    std::fs::write(dir.join("site/public/index.html"), "").unwrap();
    assert_eq!(need(&dir, &["site"]), (Some(0), String::new()));
    let odd = "need.sh does not know how to get `x`\n";
    assert_eq!(need(&dir, &["x"]), (Some(2), odd.into()));
    std::fs::remove_dir_all(dir).unwrap();
}

/// The first line of a recipe asks for what the others use, so nothing of it ran when a tool is missing.
#[test]
fn every_recipe_asks_for_its_tools_first() {
    let text = std::fs::read_to_string(root().join("justfile")).unwrap();
    let asks = |recipe: &str| {
        let head = |l: &&str| {
            let name = l.split([' ', ':']).next();
            name == Some(recipe) && l.contains(':')
        };
        let mut lines = text.lines().skip_while(|l| !head(l)).skip(1);
        let first = lines.next().unwrap_or_default().trim().to_string();
        let tools = first.strip_prefix("@bash scripts/need.sh ");
        let tools = tools.unwrap_or_else(|| panic!("{recipe}: {first}"));
        tools.split(' ').map(String::from).collect::<Vec<_>>()
    };
    for (recipe, tools) in [
        ("build", vec!["cargo"]),
        ("test", vec!["cargo"]),
        ("lint", vec!["cargo"]),
        ("coverage", vec!["cargo", "cargo-llvm-cov"]),
        ("lean", vec!["lake"]),
        ("docs", vec!["cargo"]),
        ("hooks", vec!["majordomus", "node", "cargo"]),
        ("site", vec!["cargo", "node", "npm"]),
        ("site-e2e", vec!["node", "site"]),
        ("site-audit", vec!["node", "site"]),
        ("neighbours", vec!["cargo", "node", "nmap"]),
    ] {
        assert_eq!(asks(recipe), tools, "{recipe}");
    }
}
