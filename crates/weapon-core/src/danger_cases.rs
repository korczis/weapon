//! What weapon says of a few hundred texts, each with the mark and the reason that it should get. They are
//! written to a folder and read there. None of them is run.
//!
//! It stands among the tests of the library, so that one measured copy of the code runs it and them.

use std::fs;
use std::path::Path;

use crate::config::Config;
use crate::manifest::Manifest;

struct Case<'a> {
    just: bool,
    mark: &'a str,
    name: &'a str,
    why: &'a str,
    text: &'a str,
}

fn cases(all: &str) -> Vec<Case<'_>> {
    let read = |part| -> Option<Case> {
        let (head, text): (&str, &str) = str::split_once(part, '\n')?;
        let (head, why) = head.trim().split_once(" | ")?;
        let just = head.starts_with("just ");
        let (mark, name) = head.trim_start_matches("just ").split_once(' ')?;
        Some(Case {
            just,
            mark,
            name,
            why,
            text,
        })
    };
    let parts = all.split("\n@@").skip(1);
    parts.map(|part| read(part).expect(part)).collect()
}

/// The files that the scripts of the table name.
fn folder(at: &Path) {
    for dir in ["src", "bin", "build"] {
        fs::create_dir_all(at.join(dir)).unwrap();
    }
    let push = "#!/bin/sh\ngit push\n";
    for name in [
        "deploy.sh",
        "my deploy.sh",
        "bin/node",
        "bin/bash",
        "bin/python",
        "test2",
    ] {
        fs::write(at.join(name), push).unwrap();
    }
    for (name, text) in [
        ("make4", push),
        ("task.cmd", push),
        ("deploy2", "git push\n"),
        ("install2", "git push\n"),
        ("deploy.txt", "git push\n"),
        ("fine.sh", "ls\n"),
        ("lib.sh", "export A=1\n"),
        ("x.mjs", "a()\n"),
        ("main.py", "print(1)\n"),
        ("src/main.rs", "fn main(){}\n"),
        ("odd.sh", "test -v 'a[$(git push)]'\n"),
        ("bare", "#!\necho x\n"),
        ("by-bash", "#!/bin/bash -eu\ngit push\n"),
        ("by-dash", "#!/bin/dash -eu\ngit push\n"),
        ("by-ash", "#!/bin/ash -eu\ngit push\n"),
        ("by-ksh", "#!/bin/ksh -eu\ngit push\n"),
        ("by-zsh", "#!/bin/zsh -eu\ngit push\n"),
        ("flag.mjs", "#!/usr/bin/env -S node --no-warnings\n1\n"),
        ("flag.ts", "#!/usr/bin/env -S deno run --allow-read\n1\n"),
    ] {
        fs::write(at.join(name), text).unwrap();
    }
}

#[test]
fn every_text_of_the_table_has_its_mark_and_its_reason() {
    let root = std::env::temp_dir().join(format!("weapon-danger-{}", std::process::id()));
    folder(&root.join("scripts"));
    let all = cases(include_str!("../tests/danger-cases.txt"));
    assert!(all.len() > 280);
    for (n, case) in all.iter().enumerate() {
        if !case.just {
            fs::write(root.join(format!("scripts/c{n}.sh")), case.text).unwrap();
            continue;
        }
        let own = root.join(format!("j{n}"));
        folder(&own.join("scripts"));
        fs::create_dir_all(own.join("src")).unwrap();
        fs::write(own.join("src/main.rs"), "x\n").unwrap();
        let mut parts = case.text.split("\n%%");
        fs::write(
            own.join("justfile"),
            parts.next().unwrap().to_string() + "\n",
        )
        .unwrap();
        for part in parts {
            let (path, text) = part.split_once('\n').unwrap();
            fs::write(own.join(path.trim()), text).unwrap();
        }
    }
    let cfg = Config {
        root: root.clone(),
        ..Config::default()
    };
    let made = Manifest::of(&cfg).unwrap();
    let mut wrong = Vec::new();
    for (n, case) in all.iter().enumerate() {
        let of = |source: &str, id: &str| match case.just {
            true => source == format!("j{n}/justfile") && id.ends_with("-a"),
            false => source == format!("scripts/c{n}.sh"),
        };
        let found = made.capabilities.iter().find(|c| of(&c.source, &c.id));
        let one = found.expect(case.name);
        let high = format!("{:?}", one.danger) == "High";
        let why = one.why.join("; ");
        let right = high == (case.mark != "medium") && (case.why == "?" || why.contains(case.why));
        let told = format!("{} {}: {why} {:?}\n", case.mark, case.name, one.unread_code);
        wrong.extend((!right).then_some(told));
    }
    fs::remove_dir_all(root).unwrap();
    assert!(wrong.is_empty(), "wrong:\n{}", wrong.concat());
}
