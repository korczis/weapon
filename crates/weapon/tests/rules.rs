//! The gates of two project rules: `a-stand-in-answers-to-the-real-one` and
//! `nothing-private-is-published`. Both read the files that git tracks.

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    here.canonicalize().expect("the repository")
}

/// Every tracked text file that is on disk, with its text.
fn tracked() -> Vec<(String, String)> {
    let listed = Command::new("git")
        .arg("ls-files")
        .current_dir(root())
        .output()
        .expect("git");
    let listed = String::from_utf8(listed.stdout).expect("text");
    let text = |f: &str| Some((f.to_string(), std::fs::read_to_string(root().join(f)).ok()?));
    listed.lines().filter_map(text).collect()
}

/// The site's address stands in site/config.toml. The build in Rust and robots.txt repeat it and have to
/// agree; every script, browser test and template asks for it.
#[test]
fn the_address_of_the_site_stands_once() {
    let all = tracked();
    let text = |file: &str| &all.iter().find(|(f, _)| f == file).expect(file).1;
    let line = text("site/config.toml")
        .lines()
        .find_map(|l| l.strip_prefix("base_url = "));
    let base = line.expect("a base_url").trim_matches('"');
    // The host ends at the first slash, and a site without a folder has none.
    let (host, folder) = match base.trim_start_matches("https://").split_once('/') {
        Some((_, folder)) => (base.trim_end_matches(folder).trim_end_matches('/'), folder),
        None => (base, ""),
    };
    let folder = match folder {
        "" => "/".to_string(),
        folder => format!("/{folder}/"),
    };
    let library = text("crates/weapon-site/src/lib.rs");
    assert!(library.contains(&format!("ORIGIN: &str = \"{host}\"")));
    assert!(library.contains(&format!("ROOT: &str = \"{folder}\"")));
    assert!(text("site/static/robots.txt").contains(&format!("Sitemap: {base}/sitemap.xml")));
    let asks = |f: &str| {
        f.starts_with("scripts/") || f.starts_with("site/templates/") || f.starts_with("tests/")
    };
    let typed =
        |(f, text): &&(String, String)| asks(f) && !f.ends_with(".test.mjs") && text.contains(base);
    let typed: Vec<&String> = all.iter().filter(typed).map(|(f, _)| f).collect();
    assert!(
        typed.is_empty(),
        "the address is typed in {typed:?}; ask scripts/gates/address.mjs or `d.origin`"
    );
}

/// Where the text names a former address of the site or of the repository, by its line.
fn old_addresses(text: &str) -> Vec<usize> {
    let old = [
        "korczis.github.io/weapon",
        "korczis/weapon",
        "owner:\"korczis\",name:\"weapon",
    ];
    // A longer name, such as that of a neighbour, is another one.
    let ends =
        |rest: &str| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let names = |line: &str| {
        old.iter().any(|name| {
            line.match_indices(name)
                .any(|(at, _)| ends(&line[at + name.len()..]))
        })
    };
    let lines = text.lines().enumerate().filter(|(_, line)| names(line));
    lines.map(|(n, _)| n + 1).collect()
}

/// The site and the repository moved once (ADR 0022), and an old address leads on only for a while.
#[test]
fn no_file_names_an_old_address() {
    let old = "korczis/weapon";
    for bad in [
        format!("git clone https://github.com/{old}"),
        format!("{old}/pull/1"),
    ] {
        assert_eq!(old_addresses(&format!("one\n{bad}\n")), [2]);
    }
    for good in ["ized", "-ceh-site", "_x"] {
        assert!(old_addresses(&format!("{old}{good}")).is_empty());
    }
    let own = [
        "docs/adr/0022-the-address-is-weaponized-dev.md",
        "crates/weapon/tests/rules.rs",
    ];
    let all = tracked();
    let found = all.iter().filter(|(f, _)| !own.contains(&f.as_str()));
    let found = found.map(|(f, text)| (f, old_addresses(text)));
    let found: Vec<_> = found.filter(|(_, lines)| !lines.is_empty()).collect();
    assert!(found.is_empty(), "an old address (ADR 0022): {found:?}");
    let (_, cargo) = all
        .iter()
        .find(|(f, _)| f == "Cargo.toml")
        .expect("it is tracked");
    assert!(cargo.contains("repository = \"https://github.com/korczis/weaponized\""));
}

/// The default address of the server is Config's. A script, page or browser test takes it from
/// `server` in the data of the site or of the program's pages.
#[test]
fn the_default_address_of_the_server_stands_once() {
    let bind = weapon_core::Config::default().bind;
    let folders = [
        "site/static/",
        "site/templates/",
        "site/editor/",
        "scripts/",
        "tests/",
    ];
    let asks = |f: &str| {
        let own = folders.iter().any(|folder| f.starts_with(folder));
        own && !f.ends_with(".test.mjs") && !f.ends_with(".json")
    };
    let typed = |(f, text): &&(String, String)| asks(f) && text.contains(&bind);
    let typed: Vec<String> = tracked()
        .iter()
        .filter(typed)
        .map(|(f, _)| f.clone())
        .collect();
    assert!(
        typed.is_empty(),
        "{bind} is typed in {typed:?}; take `server` from the data"
    );
}

/// The addresses of this machine that a text names, each with its port: `127.0.0.1:8787`.
fn loopback(text: &str) -> Vec<String> {
    let hosts = ["127.0.0.1:", "localhost:", "[::1]:"];
    let after = |host: &'static str| {
        text.split(host).skip(1).map(move |rest| {
            let port: String = rest.chars().take_while(char::is_ascii_digit).collect();
            (host, port)
        })
    };
    let named = hosts.into_iter().flat_map(after);
    named
        .filter(|(_, port)| !port.is_empty())
        .map(|(host, port)| format!("{host}{port}"))
        .collect()
}

/// A text for a reader names the server where Config puts it, and a neighbour where the example of
/// the configuration does. Any other port of this machine is a mistake or a second truth.
fn other_ports(texts: &[(String, String)], bind: &str, example: &str) -> Vec<String> {
    let entries = example.lines().map(|l| l.trim_start_matches("# "));
    let neighbours = entries.filter(|l| l.starts_with("url = "));
    let known: Vec<String> = neighbours.flat_map(loopback).collect();
    let read = |f: &str| {
        ["README.md", "README.cs.md"].contains(&f)
            || (f.starts_with("docs/") && f.ends_with(".md"))
            || (f.starts_with("site/i18n/") && f.ends_with(".toml"))
    };
    let odd = |(file, text): &(String, String)| {
        let named = loopback(text).into_iter();
        let odd = named.filter(|at| at != bind && !known.contains(at));
        odd.map(|at| format!("{file}: {at}")).collect::<Vec<_>>()
    };
    texts
        .iter()
        .filter(|(f, _)| read(f))
        .flat_map(odd)
        .collect()
}

#[test]
fn a_text_names_no_other_port_of_this_machine() {
    let bind = weapon_core::Config::default().bind;
    let all = tracked();
    let text = |file: &str| all.iter().find(|(f, _)| f == file).expect(file).1.clone();
    let example = text("weapon.example.toml");
    assert_eq!(other_ports(&all, &bind, &example), Vec::<String>::new());
    // The plant of the review: another port in each text that names the server.
    let holds = |(f, t): &&(String, String)| {
        t.contains(&bind) && (f.ends_with(".md") || f.starts_with("site/i18n/"))
    };
    let files: Vec<_> = all.iter().filter(holds).map(|(f, _)| f.clone()).collect();
    assert!(files.len() > 5, "{files:?}");
    for file in files.iter().filter(|f| *f != "docs/settings.md") {
        let planted = [(file.clone(), text(file).replace(&bind, "127.0.0.1:9999"))];
        assert!(!other_ports(&planted, &bind, &example).is_empty(), "{file}");
    }
    let said = "at localhost:80, [::1]:8787 and 127.0.0.1: nothing";
    assert_eq!(loopback(said), ["localhost:80", "[::1]:8787"]);
}

/// The fields in our code, and in the editor built from it, that are called local. Every other word that ends so is a host,
/// wherever it stands: a comment names one as well as a string does.
const FIELDS: [&str; 2] = ["env.local", "T.local"];

/// What in a text names a machine or a person of somebody's own network.
fn private(text: &str, code: bool) -> Vec<String> {
    let mut found = Vec::new();
    let part = |c: char| !(c.is_ascii_alphanumeric() || ['.', '-', '_'].contains(&c));
    for word in text.split(part) {
        let name = word.trim_matches('.');
        let inside = |word: &str| {
            word.parse::<Ipv4Addr>().is_ok_and(|ip| {
                let [a, b, ..] = ip.octets();
                ip.is_private() || (a == 100 && (64..128).contains(&b))
            })
        };
        let low = name.to_ascii_lowercase();
        let host = [".ts.net", ".local"].iter().any(|end| low.ends_with(end));
        let ours = code && FIELDS.contains(&name);
        if name.split(['-', '_']).any(inside) || (host && !ours) {
            found.push(name.to_string());
        }
    }
    let home = |line: &&str| {
        ["/Users/", "/home/", r"\Users\"].iter().any(|folder| {
            let mut after = line.split(folder).skip(1);
            after.any(|rest| rest.starts_with(char::is_alphanumeric))
        })
    };
    found.extend(text.lines().filter(home).map(String::from));
    found
}

#[test]
fn nothing_private_is_published() {
    // The words are put together here, so that this file holds none of them.
    for bad in [
        ["10.", "1.2.3"],
        ["192.168.", "7.0/24"],
        ["100.", "100.1.1"],
        ["192.0.2.1-172.", "16.0.9"],
        ["nas", ".local"],
        ["box.tail", ".ts.net"],
        ["/Users", "/somebody/x"],
        ["/Users", "/Somebody/x"],
        ["/home", "/Somebody/x"],
        ["C:\\Users", "\\Somebody"],
        ["NAS", ".Local"],
    ] {
        let bad = bad.concat();
        assert_eq!(private(&format!("see {bad}."), false).len(), 1, "{bad}");
        let comment = format!("let a = 1; // seen on {bad}");
        assert_eq!(private(&comment, true).len(), 1, "{comment}");
        assert_eq!(
            private(&format!("let a = \"{bad}\";"), true).len(),
            1,
            "{bad}"
        );
    }
    for good in [
        "192.0.2.7 198.51.100.0/24",
        "127.0.0.1:8787",
        "version 1.2.3",
        "`.local`",
    ] {
        assert!(private(good, false).is_empty(), "{good}");
    }
    assert!(private("field(env.local, local)", true).is_empty());
    assert!(private("field(env.local, local)", false).len() == 1);
    assert!(private("cfg.local_token", true).is_empty());
    // The file is named and the word is not: a public log would publish it again.
    let code = |file: &str| [".rs", ".js", ".mjs"].iter().any(|end| file.ends_with(end));
    let mut all = tracked();
    let read = all.len();
    all.retain(|(file, text)| !private(text, code(file)).is_empty());
    let bad: Vec<_> = all.iter().map(|(file, _)| file).collect();
    assert!(read > 100 && bad.is_empty(), "something private in {bad:?}");
}

/// The files with a test that `#[ignore]` leaves out, wherever it stands, and that the script does not
/// run: a test inside a source file is run by no script, so there it is always refused.
fn left_out(tests: &[(String, String)], script: &str) -> Vec<String> {
    let leaves = |l: &str| {
        let own = l.trim_start();
        own.starts_with("#[ignore") || (own.starts_with("#[cfg_attr(") && own.contains("ignore"))
    };
    let ignored = tests.iter().filter(|(_, text)| text.lines().any(leaves));
    let stem = |file: &str| {
        Path::new(file)
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    };
    let run = |name: &String| {
        script.lines().any(|l| {
            l.starts_with("cargo test")
                && l.contains(&format!("--test {name} "))
                && l.contains("--ignored")
        })
    };
    ignored
        .filter(|(file, _)| file.contains("/src/") || !run(&stem(file)))
        .map(|(file, _)| stem(file))
        .collect()
}

#[test]
fn every_ignored_test_runs_against_the_real_program() {
    let made_up = [(
        "a/tests/other.rs".to_string(),
        "#[ignore = \"x\"]\nfn t() {}".to_string(),
    )];
    let command = "cargo test -p weapon --test other -- --ignored";
    assert_eq!(left_out(&made_up, ""), ["other"]);
    assert_eq!(left_out(&made_up, &format!("# {command}")), ["other"]);
    assert!(left_out(&made_up, command).is_empty());
    // In a source file, indented as a module of tests is (the last remark of the review).
    for mark in ["#[ignore = \"x\"]", "#[cfg_attr(all(), ignore)]"] {
        let text = format!("mod tests {{\n    {mark}\n    fn t() {{}}\n}}");
        let inside = [("a/src/other.rs".to_string(), text)];
        assert_eq!(left_out(&inside, command), ["other"]);
    }

    let read = |file: &str| std::fs::read_to_string(root().join(file)).unwrap();
    let rust = tracked()
        .into_iter()
        .filter(|(file, _)| file.ends_with(".rs"));
    let rust: Vec<_> = rust.collect();
    assert_eq!(
        left_out(&rust, &read("scripts/neighbours.sh")),
        Vec::<String>::new()
    );
    assert!(read(".github/workflows/ci.yml").contains("run: bash scripts/neighbours.sh"));
}

/// The jobs of a workflow, each with its lines.
fn jobs(workflow: &str) -> Vec<(&str, Vec<&str>)> {
    let mut all: Vec<(&str, Vec<&str>)> = Vec::new();
    let body = workflow.split("\njobs:\n").nth(1).unwrap_or("");
    for line in body.lines() {
        let name = line.strip_prefix("  ").and_then(|l| l.strip_suffix(':'));
        match name.filter(|n| !n.starts_with([' ', '#'])) {
            Some(name) => all.push((name, Vec::new())),
            None => all.iter_mut().last().unwrap().1.push(line),
        }
    }
    all
}

/// Has a step that runs something a way not to run it, or to pass when it fails? Beside this,
/// scripts/gates/ci-model.mjs looks at every line of a step that holds a gate; it runs in such a
/// step itself.
fn loose_step(text: &str) -> bool {
    // What stands before the first step of a job belongs to none.
    let mut steps: Vec<Vec<&str>> = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        let key = line.trim().strip_prefix("- ").filter(|l| l.contains(':'));
        let job = line.starts_with("  ") && !line.starts_with("   ");
        inside = key.is_some() || (inside && !job);
        if key.is_some() {
            steps.push(Vec::new());
        }
        if inside {
            steps.last_mut().unwrap().push(key.unwrap_or(line.trim()));
        }
    }
    let starts = |step: &Vec<&str>, all: &[&str]| {
        step.iter()
            .any(|line| all.iter().any(|start| line.starts_with(start)))
    };
    let mut runs = steps.iter().filter(|s| starts(s, &["run:", "uses: ./"]));
    runs.any(|s| starts(s, &["if:", "continue-on-error:", "set +e", "run: set +e"]))
}

/// Where a workflow could publish what was not tested, or cancel a run of main.
fn ways_around(workflow: &str) -> Vec<&'static str> {
    let jobs = jobs(workflow);
    let job = |name: &str| jobs.iter().find(|(n, _)| *n == name).map(|(_, l)| &l[..]);
    let has = |name: &str, line: &str| job(name).is_some_and(|lines| lines.contains(&line));
    let head = workflow.split("\njobs:\n").next().unwrap();
    let place = |name: &str, what: &str| {
        let lines = job(name).unwrap_or_default();
        lines.iter().position(|l| l.contains(what))
    };
    let guard = place("deploy", "run: node scripts/gates/served.mjs may-publish");
    let publish = place("deploy", "uses: actions/deploy-pages@");
    let tests = ["rust", "bench", "neighbours", "lean", "experiments"];
    let always = |name: &&str| {
        let skipped = |l: &&str| l.starts_with("    if:") || l.contains("continue-on-error");
        job(name).is_some_and(|lines| !lines.iter().any(skipped))
    };
    let writes = |(_, lines): &&(&str, Vec<&str>)| {
        let own = |l: &&str| l.trim_start().starts_with("permissions:");
        lines.iter().any(own)
    };
    let writers: Vec<_> = jobs.iter().filter(writes).map(|(name, _)| *name).collect();
    // The site is built from what each of these jobs said, in this run.
    let kept = |name: &&str| {
        let (shell, artifact) = (
            format!("scripts/evidence.sh {name} -eo pipefail {{0}}"),
            format!("name: evidence-{name}"),
        );
        place(name, &shell).is_some() && place(name, &artifact).is_some()
    };
    let taken = place("site", "pattern: evidence-*");
    let rules = [
        (
            tests.iter().all(kept)
                && taken.is_some()
                && taken < place("site", "uses: ./.github/actions/site"),
            "the site is built without what a job said",
        ),
        (
            place("rust", "scripts/evidence.sh demo -eo pipefail {0}").is_some()
                && place("rust", "run: bash demo/tests/e2e.test.sh")
                    < place("rust", "name: evidence-rust")
                && place("rust", "path: evidence/").is_some(),
            "the site is built without what the demo said",
        ),
        (
            head.contains("\nname: ci\n"),
            "the workflow is not called ci",
        ),
        (
            head.contains("  push:\n    branches: [main]\n  pull_request:\n  workflow_dispatch:\n"),
            "it does not run for main, for a pull request and by hand",
        ),
        (
            head.contains("  cancel-in-progress: ${{ github.event_name == 'pull_request' }}\n")
                && head.contains("== 'pull_request' && github.ref || github.run_id }}\n"),
            "a merge can cancel a run of main",
        ),
        (
            has(
                "site",
                "    needs: [rust, bench, neighbours, lean, experiments]",
            ),
            "the site does not wait for the tests",
        ),
        (
            tests.iter().chain(&["site", "verify"]).all(always),
            "a job that has to pass may be skipped or may fail",
        ),
        (
            has("deploy", "    needs: site"),
            "the deploy does not wait for the site",
        ),
        (
            has(
                "deploy",
                "    if: github.ref == 'refs/heads/main' && github.event_name != 'pull_request'",
            ),
            "something else than main can be deployed",
        ),
        (
            guard.is_some() && guard < publish,
            "an older commit can replace a newer site",
        ),
        (
            head.contains("\npermissions:\n  contents: read\n\n")
                && writers == ["deploy"]
                && has("deploy", "    permissions:"),
            "another job than the deploy may write",
        ),
        (
            has("verify", "    name: Verify production") && has("verify", "    needs: deploy"),
            "production is not verified after the deploy",
        ),
        (
            place("rust", "uses: taiki-e/install-action@just").is_some()
                && place("rust", "uses: taiki-e/install-action@just")
                    < place("rust", "run: bash scripts/coverage.sh"),
            "the tests rely on a cache for just, which they start",
        ),
        (!loose_step(workflow), "a step may be skipped or may fail"),
    ];
    let broken = rules.iter().filter(|(holds, _)| !holds);
    broken.map(|(_, why)| *why).collect()
}

/// The step that runs scripts/gates/ci-model.mjs, whole. That gate judges every other line, and a
/// step that does not run cannot say so.
const JUDGE: &str = "
    - name: Judge the features, the CI model and the gates themselves
      shell: bash scripts/evidence.sh gates -eo pipefail {0}
      env:
        # The baselines may only shrink. After a push they are compared with main as it was before it.
        BEFORE: ${{ github.event_name == 'push' && github.event.before || '' }}
      run: |
        node --test --test-reporter=spec --experimental-test-coverage \
--test-coverage-include=scripts/gates/*.mjs \
--test-coverage-lines=100 tests/gates.test.mjs
        node scripts/gates/ci-model.mjs
        node scripts/gates/proofs.mjs
        node scripts/gates/rules.mjs
        node scripts/gates/generated.mjs
        node scripts/gates/numbers.mjs
        node scripts/gates/translations.mjs
        node scripts/gates/papers.mjs
        node scripts/gates/uses.mjs
        node scripts/gates/read.mjs
        node scripts/gates/existence.mjs
        node scripts/gates/operations.mjs
    - name: ";

/// What every step gets from the workflow.
const GIVEN: &str = "
env:
  CARGO_TERM_COLOR: always
  # Bypass the machine-wide sccache-mesh rustc wrapper (sccache not on the runner PATH) and keep CI \
hermetic.
  RUSTC_WRAPPER: \"\"
  # Public repo: force the public registry so no private mirror can be used.
  CARGO_REGISTRIES_CRATES_IO_PROTOCOL: sparse

defaults:
  run:
    shell: bash

jobs:
";

/// Does the step of the CI model run as it stands here, with nothing set around it?
fn is_judged(workflow: &str, action: &str) -> bool {
    let site = jobs(workflow).into_iter().find(|(name, _)| *name == "site");
    let (_, lines) = site.expect("the job site");
    let mut head = lines.iter().take_while(|l| **l != "    steps:");
    let plain = [
        "name:",
        "needs:",
        "runs-on: ubuntu-latest",
        "timeout-minutes:",
    ];
    action.contains(JUDGE)
        && workflow.contains(GIVEN)
        && lines.contains(&"      - uses: ./.github/actions/site")
        && head.all(|l| plain.iter().any(|key| l.trim().starts_with(key)))
        && ![workflow, action].iter().any(|t| t.contains("GITHUB_ENV"))
}

#[test]
fn the_step_that_judges_the_others_runs() {
    let read = |file: &str| std::fs::read_to_string(root().join(file)).unwrap();
    let ci = read(".github/workflows/ci.yml");
    let site = read(".github/actions/site/action.yml");
    assert!(is_judged(&ci, &site));
    let judge =
        "the gates themselves\n      shell: bash scripts/evidence.sh gates -eo pipefail {0}\n";
    for (from, to) in [
        (
            judge,
            "the gates themselves\n      shell: bash -n -eo pipefail {0}\n",
        ),
        (
            judge,
            "the gates themselves\n      shell: true -eo pipefail {0}\n",
        ),
        ("        node scripts/gates/ci-model.mjs\n", ""),
        (
            "        BEFORE: ",
            "        NODE_OPTIONS: --version\n        BEFORE: ",
        ),
        (
            "      run: bash scripts/site-build.sh\n",
            "      run: echo A=b >> \"$GITHUB_ENV\"\n",
        ),
    ] {
        assert!(site.contains(from), "{from}");
        assert!(!is_judged(&ci, &site.replacen(from, to, 1)), "{to}");
    }
    let name = "    name: site in both languages\n";
    for (from, to) in [
        (
            "  RUSTC_WRAPPER: \"\"\n",
            "  RUSTC_WRAPPER: \"\"\n  NODE_OPTIONS: --version\n",
        ),
        ("    shell: bash\n\njobs:", "    shell: true {0}\n\njobs:"),
        (
            name,
            "    name: site in both languages\n    env:\n      NODE_OPTIONS: --version\n",
        ),
        (
            name,
            "    name: site in both languages\n    container: somebody/else\n",
        ),
        ("      - uses: ./.github/actions/site\n", ""),
    ] {
        assert!(ci.contains(from), "{from}");
        assert!(!is_judged(&ci.replacen(from, to, 1), &site), "{to}");
    }
}

/// A certificate ends and a record changes without a deploy, so the domain is asked every day too. The
/// gate `ci-model` holds the steps of the workflow; when it runs is held here.
#[test]
fn the_domain_is_asked_every_day() {
    let text = std::fs::read_to_string(root().join(".github/workflows/domain.yml")).unwrap();
    let daily = |text: &str| {
        let times: Vec<&str> = text
            .lines()
            .filter_map(|l| l.split("cron: '").nth(1))
            .collect();
        let every = |time: &&str| {
            let fields: Vec<&str> = time.trim_end_matches('\'').split(' ').collect();
            let [minute, hour, rest @ ..] = &fields[..] else {
                return false;
            };
            [minute, hour].iter().all(|n| n.parse::<u8>().is_ok()) && rest == ["*", "*", "*"]
        };
        text.contains("\non:\n  schedule:\n") && times.len() == 1 && times.iter().all(every)
    };
    assert!(daily(&text));
    for (from, to) in [
        ("* * *'", "* * 1'"),
        ("  schedule:\n", "  push:\n"),
        ("    - cron: '17 5 * * *'\n", ""),
    ] {
        assert!(text.contains(from), "{from}");
        assert!(!daily(&text.replacen(from, to, 1)), "{to}");
    }
}

#[test]
fn only_what_passed_the_tests_is_published() {
    let ci = std::fs::read_to_string(root().join(".github/workflows/ci.yml")).unwrap();
    assert_eq!(ways_around(&ci), Vec::<&str>::new());
    let site = std::fs::read_to_string(root().join(".github/actions/site/action.yml")).unwrap();
    assert!(!loose_step(&site));
    for (from, to) in [
        (
            "    - name: Judge the",
            "    - if: false\n      name: Judge the",
        ),
        (
            "      run: node scripts/gates/site-audit.mjs\n",
            "      run: |\n        set +e\n        node scripts/gates/site-audit.mjs\n",
        ),
        (
            "    - name: Test both",
            "    - continue-on-error: true\n      name: Test both",
        ),
    ] {
        assert!(site.contains(from), "{from}");
        assert!(loose_step(&site.replacen(from, to, 1)), "{to}");
    }
    // Nothing publishes beside it.
    let publishes = |(file, text): &(String, String)| {
        file.starts_with(".github/") && text.contains("uses: actions/deploy-pages@")
    };
    let all: Vec<_> = tracked().into_iter().filter(publishes).collect();
    assert_eq!(all.len(), 1);

    // And the build in CI stops without the results (crates/weapon-site/src/results.rs).
    let build = std::fs::read_to_string(root().join("scripts/site-build.sh")).unwrap();
    assert!(build.contains("    evidence ${CI:+demanded}\n"));

    let needs = "    needs: [rust, bench, neighbours, lean, experiments]\n";
    let only_main =
        "    if: github.ref == 'refs/heads/main' && github.event_name != 'pull_request'\n";
    let guard = "        run: node scripts/gates/served.mjs may-publish\n";
    let limit = "    timeout-minutes: 65\n";
    for (from, to, why) in [
        ("\nname: ci\n", "\nname: checks\n", "called ci"),
        ("  pull_request:\n", "", "for a pull request"),
        (
            "cancel-in-progress: ${{ github.event_name == 'pull_request' }}",
            "cancel-in-progress: true",
            "cancel a run",
        ),
        (
            "github.event_name == 'pull_request' && github.ref || github.run_id",
            "github.ref",
            "cancel a run",
        ),
        (
            "scripts/evidence.sh lean -eo pipefail {0}",
            "{0}",
            "without what a job said",
        ),
        (
            "scripts/evidence.sh demo -eo pipefail {0}",
            "{0}",
            "without what the demo said",
        ),
        (
            "name: evidence-experiments",
            "name: experiments",
            "without what a job said",
        ),
        (
            "          pattern: evidence-*\n",
            "",
            "without what a job said",
        ),
        (needs, "", "wait for the tests"),
        (
            needs,
            "    needs: [rust, bench, neighbours, lean]\n",
            "wait for the tests",
        ),
        (
            "    name: lean4 proofs\n",
            "    if: false\n",
            "may be skipped",
        ),
        (
            limit,
            "    timeout-minutes: 65\n    continue-on-error: true\n",
            "may fail",
        ),
        ("    needs: site\n", "", "wait for the site"),
        (only_main, "", "than main"),
        (guard, "", "older commit"),
        (
            "\npermissions:\n  contents: read\n",
            "\npermissions:\n  contents: write\n",
            "may write",
        ),
        (limit, "    permissions:\n      pages: write\n", "may write"),
        (limit, "    permissions: write-all\n", "may write"),
        (
            "    permissions:\n      contents: read\n      deployments",
            "    permissions: write-all\n    env:\n      deployments",
            "may write",
        ),
        (
            "      - name: Test + 100% coverage gate\n",
            "      - name: Test + 100% coverage gate\n        if: false\n",
            "a step may be skipped",
        ),
        (
            "      - uses: ./.github/actions/site\n",
            "      - uses: ./.github/actions/site\n        continue-on-error: true\n",
            "a step may be skipped",
        ),
        (
            "      - uses: taiki-e/install-action@just\n",
            "",
            "rely on a cache",
        ),
        ("name: Verify production", "name: check", "not verified"),
        ("    needs: deploy\n", "", "not verified"),
    ] {
        assert!(ci.contains(from), "{from}");
        let told = ways_around(&ci.replacen(from, to, 1));
        assert!(told.iter().any(|t| t.contains(why)), "{to}: {told:?}");
    }
}

/// The compiler refuses unchecked code in every crate, and the one place that is let through is the file that
/// opens native plugins.
#[test]
fn unsafe_code_is_refused_by_the_compiler_outside_one_file() {
    let all = tracked();
    let mut crates = 0;
    for (file, text) in &all {
        let Some(name) = file.strip_prefix("crates/") else {
            continue;
        };
        if let Some(name) = name.strip_suffix("/Cargo.toml") {
            let level = if name == "weapon-core" {
                "deny"
            } else {
                "forbid"
            };
            let manifest: toml::Value = toml::from_str(text).expect(file);
            assert_eq!(
                manifest["lints"]["rust"]["unsafe_code"].as_str(),
                Some(level),
                "{file}"
            );
            crates += 1;
        }
    }
    assert!(crates > 6, "only {crates} crates were read");
    let sign = concat!("allow(", "unsafe_code");
    let lets: Vec<_> = all
        .iter()
        .filter(|(f, t)| f.ends_with(".rs") && t.contains(sign))
        .collect();
    assert_eq!(lets.len(), 1);
    let (file, text) = lets[0];
    assert_eq!(file, "crates/weapon-core/src/lib.rs");
    let next = text
        .split(sign)
        .nth(1)
        .and_then(|after| after.lines().nth(1));
    assert_eq!(text.matches(sign).count(), 1);
    assert_eq!(next, Some("pub mod plugin_ffi;"));
}
