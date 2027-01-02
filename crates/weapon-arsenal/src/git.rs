//! What git may tell about a repository on this machine: six reads, each a program of the catalog.
//!
//! A repository is input from somebody else. Its configuration and attributes name programs, and a plain
//! `git log` can start one. So these entries hold only commands that read commits, trees and refs, and
//! never the index or the work tree, where git runs what an attribute names and no switch stops it.
//! ADR 0028 says which switch closes what, and which reads are left out for it.

use crate::catalog::Arg::{Fixed, Takes};
use crate::catalog::{Exit, Gives, LeftOut, Mode, Tool};
use crate::param::{Kind, Param, Source, Spelling, Words};
use crate::parse;

/// The whole environment of git. What stands here wins over the configuration of the repository.
const ENV: &[&str] = &[
    // Nothing of the machine or of the user, so a run depends on the repository alone.
    "GIT_CONFIG_NOSYSTEM=1",
    "GIT_CONFIG_GLOBAL=/dev/null",
    // No way to a remote is called `none`, so none is open.
    "GIT_ALLOW_PROTOCOL=none",
    "GIT_OPTIONAL_LOCKS=0",
    // A commit is shown as it is and not as the one that the repository puts in its place.
    "GIT_NO_REPLACE_OBJECTS=1",
    // A path is a path: no `:(attr:x)` and no `*`.
    "GIT_LITERAL_PATHSPECS=1",
    "GIT_CONFIG_COUNT=3",
    "GIT_CONFIG_KEY_0=core.fsmonitor",
    "GIT_CONFIG_VALUE_0=false",
    // It can name any file, also one that never ends.
    "GIT_CONFIG_KEY_1=mailmap.file",
    "GIT_CONFIG_VALUE_1=/dev/null",
    "GIT_CONFIG_KEY_2=core.quotePath",
    "GIT_CONFIG_VALUE_2=false",
];

/// The folder is given with `-C` and not with `--git-dir`, which would skip the question whether the
/// repository belongs to the user.
const REPO: Param = Param {
    name: "repo",
    kind: Kind::Folder,
    source: Source::Caller,
    spelling: Spelling::Flag("-C"),
    unit: None,
    min: None,
    max: None,
    default: Some("."),
    required: false,
    repeatable: false,
    conflicts: &[],
    help: Words {
        en: "The folder of the repository, or one inside it; without it, the folder you are in",
        cs: "Složka repozitáře nebo složka v něm; bez ní ta, ve které jste",
    },
};

const AT: Param = Param {
    name: "at",
    kind: Kind::Revision,
    spelling: Spelling::Positional,
    default: Some("HEAD"),
    help: Words {
        en: "The commit to start from: a hash, a branch, a tag or `HEAD~2`; without it, `HEAD`",
        cs: "Commit, od kterého se začne: otisk, větev, značka nebo `HEAD~2`; bez něj `HEAD`",
    },
    ..REPO
};

const PATH: Param = Param {
    name: "path",
    kind: Kind::Text,
    spelling: Spelling::Positional,
    default: None,
    repeatable: true,
    help: Words {
        en: "Only this file or folder, as the repository names it; it can be given more than once",
        cs: "Jen tento soubor nebo složka, jak je zná repozitář; lze zadat víckrát",
    },
    ..REPO
};

const PATCH: Param = Param {
    name: "patch",
    kind: Kind::Flag,
    spelling: Spelling::Switch("-p"),
    default: None,
    help: Words {
        en: "Show the changed lines too, not only how many there are in each file",
        cs: "Ukázat i změněné řádky, nejen kolik jich v kterém souboru je",
    },
    ..REPO
};

const LINES: &[Gives] = &[Gives {
    name: "line",
    kind: Kind::Text,
}];

const EXITS: &[Exit] = &[
    Exit {
        code: Some(0),
        means: "It ended by itself",
    },
    Exit {
        code: Some(128),
        means:
            "git gave up: this is no repository, it belongs to another user, or it does not hold \
                what was asked for; the error output says which",
    },
    Exit {
        code: Some(129),
        means: "It did not understand its command line; git before 2.45 does not know this one",
    },
    Exit {
        code: None,
        means: "The program failed",
    },
];

const ELSEWHERE: LeftOut = LeftOut {
    flags: "--git-dir --work-tree --namespace --bare --config-env --exec-path --attr-source \
            --paginate",
    why: "It points git at another repository, configuration or program than the ones weapon \
          hands it",
};

/// The options of a comparison that change its form.
macro_rules! form {
    () => {
        "-s -u -z -U -W -X --no-patch --unified --raw --patch-with-raw --patch-with-stat --stat \
         --compact-summary --shortstat --summary --dirstat --cumulative --dirstat-by-file \
         --name-only --name-status --check --binary --full-index --abbrev --color --color-moved \
         --no-color-moved --color-moved-ws --no-color-moved-ws --color-words --word-diff \
         --word-diff-regex --ws-error-highlight --src-prefix --dst-prefix --no-prefix \
         --default-prefix --line-prefix --output-indicator-new --output-indicator-old \
         --output-indicator-context --inter-hunk-context --function-context"
    };
}

/// Those that change what counts as a difference, or choose some of them.
macro_rules! compares {
    () => {
        "-a -b -w -B -D -G -I -M -R -S -l --text --ignore-all-space --ignore-blank-lines \
         --ignore-cr-at-eol --ignore-matching-lines --ignore-space-at-eol --ignore-space-change \
         --ignore-submodules --indent-heuristic --no-indent-heuristic --minimal --patience \
         --histogram --anchored --diff-algorithm --break-rewrites --find-renames --find-copies \
         --find-copies-harder --no-renames --rename-empty --no-rename-empty \
         --irreversible-delete --ita-invisible-in-index --pickaxe-all --pickaxe-regex \
         --find-object --diff-filter --max-depth --relative --no-relative --rotate-to --skip-to"
    };
}

/// Those that say how a commit is written.
macro_rules! commits {
    () => {
        "--oneline --abbrev-commit --no-abbrev-commit --encoding --expand-tabs --no-expand-tabs \
         --notes --show-notes --show-notes-by-default --standard-notes --no-standard-notes \
         --combined-all-paths --cc --dd -c -m -t --no-diff-merges"
    };
}

const FORM: LeftOut = LeftOut {
    flags: form!(),
    why: "It changes the form of the output, which stays the counts and, with `patch`, the lines",
};

const COMPARES: LeftOut = LeftOut {
    flags: compares!(),
    why:
        "It changes what counts as a difference or shows only some; that needs a parameter of its \
          own and is not built",
};

const OUTPUT: LeftOut = LeftOut {
    flags: "--output",
    why: "It writes a file, and weapon passes the output on itself",
};

pub(crate) const LOG: Tool = Tool {
    id: "git-log",
    program: "git",
    mode: Mode::Local,
    about: "The commits of a repository, one a line: hash, time, author and subject",
    args: &[
        // First, so that a git that does not know it ends before it looks at the repository.
        Fixed("--no-lazy-fetch"),
        Takes(REPO),
        Fixed("log"),
        // Without a form of its own it takes `format.pretty`, and `%G?` in that starts gpg.
        Fixed("--format=%H%x09%cI%x09%an%x09%s"),
        Fixed("--no-show-signature"),
        Fixed("--fixed-strings"),
        Takes(Param {
            name: "count",
            kind: Kind::Int,
            spelling: Spelling::Flag("--max-count"),
            unit: Some("commits"),
            min: Some(1),
            max: Some(100_000),
            default: Some("100"),
            help: Words {
                en: "How many commits at most; without it, 100",
                cs: "Nejvýš kolik commitů; bez něj 100",
            },
            ..REPO
        }),
        Takes(Param {
            name: "author",
            kind: Kind::Text,
            spelling: Spelling::Flag("--author"),
            default: None,
            help: Words {
                en: "Only commits with this text in the name or address of the author",
                cs: "Jen commity s tímto textem ve jménu nebo adrese autora",
            },
            ..REPO
        }),
        Takes(Param {
            name: "message",
            kind: Kind::Text,
            spelling: Spelling::Flag("--grep"),
            default: None,
            help: Words {
                en: "Only commits with this text in the message",
                cs: "Jen commity s tímto textem ve zprávě",
            },
            ..REPO
        }),
        Takes(Param {
            name: "first-parent",
            spelling: Spelling::Switch("--first-parent"),
            help: Words {
                en: "Follow only the first parent of a merge",
                cs: "U sloučení jít jen po prvním rodiči",
            },
            ..PATCH
        }),
        Fixed("--end-of-options"),
        Takes(AT),
        Takes(Param {
            name: "without",
            spelling: Spelling::Around("^", ""),
            default: None,
            help: Words {
                en: "Leave out what this commit already holds, such as `main`",
                cs: "Vynechat, co už obsahuje tento commit, třeba `main`",
            },
            ..AT
        }),
        Fixed("--"),
        Takes(PATH),
    ],
    env: ENV,
    gives: LINES,
    exits: EXITS,
    leaves_out: &[
        LeftOut {
            flags: "--show-signature --remerge-diff --textconv --ext-diff --alternate-refs",
            why: "It lets the repository start a program of its choice",
        },
        ELSEWHERE,
        OUTPUT,
        LeftOut {
            flags: concat!(
                "-p -r -O --patch --numstat --submodule --diff-merges --no-ext-diff --no-textconv \
                 --no-color ",
                form!(),
                " ",
                compares!()
            ),
            why: "It shows what a commit changed; `git-show` and `git-diff` do that",
        },
        LeftOut {
            flags: concat!(
                commits!(),
                " --pretty --no-notes --decorate --no-decorate --decorate-refs \
                 --decorate-refs-exclude --clear-decorations --source --log-size --parents \
                 --children --graph --graph-indent --no-graph-indent --graph-lane-limit \
                 --show-linear-break --date --relative-date --mailmap --no-mailmap --use-mailmap \
                 --no-use-mailmap"
            ),
            why: "It changes the form of the output, which stays one commit a line",
        },
        LeftOut {
            flags: "-g --all --branches --tags --remotes --glob --exclude --exclude-hidden \
                    --reflog --walk-reflogs --grep-reflog --bisect --stdin --not --merge \
                    --ignore-missing --single-worktree --no-walk --do-walk",
            why: "It starts from other commits than the one you name; `git-refs` lists what there \
                  is",
        },
        LeftOut {
            flags: "-i -n -E -F -P --since --after --since-as-filter --until --before --committer \
                    --all-match --invert-grep --regexp-ignore-case --basic-regexp \
                    --extended-regexp --perl-regexp --merges --no-merges --min-parents \
                    --max-parents --no-min-parents --no-max-parents --skip --max-count-oldest \
                    --exclude-first-parent-only --cherry --cherry-mark --cherry-pick --left-only \
                    --right-only --left-right --boundary --maximal-only --remove-empty --follow \
                    -L --full-history --dense --sparse --simplify-merges \
                    --simplify-by-decoration --ancestry-path --show-pulls --full-diff \
                    --topo-order --date-order --author-date-order --reverse",
            why: "It chooses or orders the commits in another way; that needs a parameter of its \
                  own and is not built",
        },
    ],
    reader: parse::unread,
};

pub(crate) const SHOW: Tool = Tool {
    id: "git-show",
    program: "git",
    mode: Mode::Local,
    about: "One commit with its message and the files it changed, or one file as it was",
    args: &[
        Fixed("--no-lazy-fetch"),
        Takes(REPO),
        Fixed("show"),
        // A form that git itself defines, which a repository cannot define anew.
        Fixed("--pretty=fuller"),
        Fixed("--date=iso-strict"),
        Fixed("--no-show-signature"),
        Fixed("--no-notes"),
        Fixed("--no-mailmap"),
        // `remerge` would start the merge drivers of the repository.
        Fixed("--diff-merges=dense-combined"),
        Fixed("--no-ext-diff"),
        Fixed("--no-textconv"),
        Fixed("--no-color"),
        // `diff` and `log` would start a git inside the submodule.
        Fixed("--submodule=short"),
        Fixed("-O/dev/null"),
        Fixed("--numstat"),
        Takes(PATCH),
        Fixed("--end-of-options"),
        Takes(Param {
            name: "what",
            kind: Kind::Object,
            help: Words {
                en: "The commit or tag, or a file in a commit as `HEAD:README.md`; without it, \
                     `HEAD`",
                cs: "Commit nebo značka, nebo soubor v commitu jako `HEAD:README.md`; bez něj \
                     `HEAD`",
            },
            ..AT
        }),
        Fixed("--"),
        Takes(PATH),
    ],
    env: ENV,
    gives: LINES,
    exits: EXITS,
    leaves_out: &[
        LeftOut {
            flags: "--show-signature --remerge-diff --textconv --ext-diff",
            why: "It lets the repository start a program of its choice",
        },
        ELSEWHERE,
        OUTPUT,
        LeftOut {
            flags: concat!(commits!(), " --format"),
            why: "It changes how the commit is written, and that stays the same for every \
                  repository",
        },
        FORM,
        COMPARES,
    ],
    reader: parse::unread,
};

pub(crate) const DIFF: Tool = Tool {
    id: "git-diff",
    program: "git",
    mode: Mode::Local,
    about: "What changed between two commits, with the added and removed lines of each file",
    args: &[
        Fixed("--no-lazy-fetch"),
        Takes(REPO),
        Fixed("diff"),
        Fixed("--no-ext-diff"),
        Fixed("--no-textconv"),
        Fixed("--no-color"),
        Fixed("--submodule=short"),
        Fixed("-O/dev/null"),
        Fixed("--numstat"),
        Takes(PATCH),
        Fixed("--end-of-options"),
        // `^FROM TO` is `FROM..TO`. Outside a repository git compares two names as files, and
        // these are none.
        Takes(Param {
            name: "from",
            spelling: Spelling::Around("^", ""),
            default: None,
            required: true,
            help: Words {
                en: "The commit to compare with, the older one as a rule",
                cs: "Commit, se kterým se porovnává, zpravidla ten starší",
            },
            ..AT
        }),
        Takes(Param {
            name: "to",
            help: Words {
                en: "The commit that is compared; without it, `HEAD`",
                cs: "Commit, který se porovnává; bez něj `HEAD`",
            },
            ..AT
        }),
        Fixed("--"),
        Takes(PATH),
    ],
    env: ENV,
    gives: LINES,
    exits: EXITS,
    leaves_out: &[
        LeftOut {
            flags: "--textconv --ext-diff",
            why: "It lets the repository start a program of its choice",
        },
        LeftOut {
            flags: "--cached --staged --base --ours --theirs -0 -1 -2 -3 --no-index",
            why: "It compares the index or the work tree, where git starts filters of the \
                  repository or writes to it, or files outside a repository",
        },
        ELSEWHERE,
        OUTPUT,
        LeftOut {
            flags: "--exit-code --quiet --merge-base",
            why: "It is not built; the output says whether there is a difference",
        },
        FORM,
        COMPARES,
    ],
    reader: parse::unread,
};

pub(crate) const FILES: Tool = Tool {
    id: "git-files",
    program: "git",
    mode: Mode::Local,
    about: "The files of a commit, one a line: mode, type, hash and path",
    args: &[
        Fixed("--no-lazy-fetch"),
        Takes(REPO),
        Fixed("ls-tree"),
        Fixed("-r"),
        Fixed("--end-of-options"),
        Takes(Param {
            help: Words {
                en: "The commit whose files are listed; without it, `HEAD`",
                cs: "Commit, jehož soubory se vypíšou; bez něj `HEAD`",
            },
            ..AT
        }),
        // It would take `--` for a path. None begins with `-`.
        Takes(PATH),
    ],
    env: ENV,
    gives: LINES,
    exits: EXITS,
    leaves_out: &[
        ELSEWHERE,
        LeftOut {
            flags: "-l --long",
            why: "It needs the content of every file, which a partial clone does not have",
        },
        LeftOut {
            flags: "-d -t -z --abbrev --format --full-name --full-tree --name-only --name-status \
                    --object-only",
            why: "It changes the form of the output, which stays one file a line",
        },
    ],
    reader: parse::unread,
};

pub(crate) const BLAME: Tool = Tool {
    id: "git-blame",
    program: "git",
    mode: Mode::Local,
    about: "Each line of a file with the commit, author and time that it comes from",
    args: &[
        Fixed("--no-lazy-fetch"),
        Takes(REPO),
        Fixed("blame"),
        Fixed("--no-textconv"),
        Fixed("--date=iso-strict"),
        // This command alone knows no `--end-of-options`. A revision begins with no `-`. It is never
        // left out, because without one git reads the work tree through the filters.
        Takes(Param {
            help: Words {
                en: "The commit in which the file is read; without it, `HEAD`",
                cs: "Commit, ve kterém se soubor čte; bez něj `HEAD`",
            },
            ..AT
        }),
        Fixed("--"),
        Takes(Param {
            name: "file",
            required: true,
            repeatable: false,
            help: Words {
                en: "The file, as the repository names it",
                cs: "Soubor, jak ho zná repozitář",
            },
            ..PATH
        }),
    ],
    env: ENV,
    gives: LINES,
    exits: EXITS,
    leaves_out: &[
        ELSEWHERE,
        LeftOut {
            flags: "--contents --ignore-revs-file -S",
            why: "It reads another file than the one in the commit",
        },
        LeftOut {
            flags: "-L -M -w --diff-algorithm --first-parent --ignore-rev --reverse",
            why: "It follows the lines in another way or shows only some, as `-C` does behind \
                  `blame`; that needs a parameter of its own and is not built",
        },
        LeftOut {
            flags:
                "-b -c -e -f -h -l -n -p -s -t --abbrev --color-by-age --color-lines --encoding \
                    --incremental --line-porcelain --porcelain --progress --no-progress --root \
                    --score-debug --show-email --show-name --show-number --show-stats",
            why: "It changes the form of the output, which stays one line of the file a line",
        },
    ],
    reader: parse::unread,
};

pub(crate) const REFS: Tool = Tool {
    id: "git-refs",
    program: "git",
    mode: Mode::Local,
    about: "The branches, tags and other refs of a repository, one a line: hash, type and name",
    args: &[
        Fixed("--no-lazy-fetch"),
        Takes(REPO),
        Fixed("for-each-ref"),
        // `%(signature)` in a form would start gpg.
        Fixed("--format=%(objectname)%09%(objecttype)%09%(refname)"),
        Fixed("--end-of-options"),
        Takes(Param {
            name: "under",
            help: Words {
                en:
                    "Only refs under this name, such as `refs/tags`; it can be given more than once",
                cs: "Jen to, co je pod tímto jménem, třeba `refs/tags`; lze zadat víckrát",
            },
            ..PATH
        }),
    ],
    env: ENV,
    gives: LINES,
    exits: EXITS,
    leaves_out: &[
        ELSEWHERE,
        LeftOut {
            flags: "--shell --perl --python --tcl --color --omit-empty",
            why: "It changes the form of the output, which stays one ref a line",
        },
        LeftOut {
            flags: "--contains --no-contains --merged --no-merged --points-at --count --exclude \
                    --ignore-case --include-root-refs --sort --start-after --stdin",
            why: "It chooses or orders the refs in another way; that needs a parameter of its own \
                  and is not built",
        },
    ],
    reader: parse::unread,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{get, Wrapped};
    use crate::param::Given;

    const READS: [&str; 6] = [
        "git-log",
        "git-show",
        "git-diff",
        "git-files",
        "git-blame",
        "git-refs",
    ];

    fn plan(id: &str, given: Given) -> Result<String, String> {
        let plan = Wrapped::plan(get(id)?, None, given, None)?;
        assert_eq!((plan.input, plan.target, &*plan.env), (None, None, ENV));
        Ok(plan.argv.join(" "))
    }

    #[test]
    fn the_command_line_of_every_read_is_pinned() {
        let compared = "--no-ext-diff --no-textconv --no-color --submodule=short -O/dev/null \
                        --numstat";
        let show = format!(
            "show --pretty=fuller --date=iso-strict --no-show-signature --no-notes --no-mailmap \
             --diff-merges=dense-combined {compared}"
        );
        let log = "log --format=%H%x09%cI%x09%an%x09%s --no-show-signature --fixed-strings \
                   --max-count";
        let repo = ("repo", "/a b");
        for (id, given, wanted) in [
            (
                "git-log",
                &[repo][..],
                format!("{log} 100 --end-of-options HEAD --"),
            ),
            (
                "git-log",
                &[
                    repo,
                    ("at", "v1^2~3"),
                    ("author", "a b"),
                    ("count", "007"),
                    ("first-parent", "true"),
                    ("message", "$(id)"),
                    ("path", "a"),
                    ("path", "b c"),
                    ("without", "main"),
                ],
                format!(
                    "{log} 7 --author a b --grep $(id) --first-parent --end-of-options v1^2~3 \
                     ^main -- a b c"
                ),
            ),
            (
                "git-show",
                &[repo, ("what", "HEAD:a b.txt")],
                format!("{show} --end-of-options HEAD:a b.txt --"),
            ),
            (
                "git-show",
                &[repo, ("patch", "true"), ("path", "a")],
                format!("{show} -p --end-of-options HEAD -- a"),
            ),
            (
                "git-diff",
                &[repo, ("from", "a"), ("patch", "true"), ("path", "c")],
                format!("diff {compared} -p --end-of-options ^a HEAD -- c"),
            ),
            (
                "git-files",
                &[repo, ("at", "main"), ("path", "src")],
                "ls-tree -r --end-of-options main src".into(),
            ),
            (
                "git-blame",
                &[repo, ("file", "a")],
                "blame --no-textconv --date=iso-strict HEAD -- a".into(),
            ),
            (
                "git-refs",
                &[repo, ("under", "refs/tags")],
                "for-each-ref --format=%(objectname)%09%(objecttype)%09%(refname) \
                 --end-of-options refs/tags"
                    .into(),
            ),
        ] {
            let wanted = format!("--no-lazy-fetch -C /a b {wanted}");
            assert_eq!(plan(id, given).unwrap(), wanted);
        }
        // Without a name it is the folder the user is in, told whole.
        let here = std::env::current_dir().unwrap();
        let wanted = format!("--no-lazy-fetch -C {} for-each-ref", here.display());
        assert!(plan("git-refs", &[]).unwrap().starts_with(&wanted));
    }

    /// No value of any read becomes an option, and no revision becomes two or none.
    #[test]
    fn a_value_never_becomes_an_option() {
        for id in READS {
            let params = get(id).unwrap().params();
            let needed = |but: &str| -> Vec<(&str, &str)> {
                let other = params.iter().filter(|p| p.required && p.name != but);
                other.map(|p| (p.name, "a")).collect()
            };
            for param in &params {
                for value in ["--output=/tmp/x", "-c", " -p", "", "a\nb", "a\0"] {
                    let mut given = needed(param.name);
                    given.push((param.name, value));
                    let why = plan(id, &given).unwrap_err();
                    assert!(why.ends_with(&format!("as `{}`", param.name)), "{why}");
                }
            }
            for name in ["c", "textconv", "ext-diff", "output"] {
                let mut given = needed("");
                given.push((name, "a"));
                let why = plan(id, &given).unwrap_err();
                assert!(why.ends_with(&format!("no parameter `{name}`")), "{why}");
            }
        }
        for (id, given, wanted) in [
            ("git-diff", &[][..], "`git-diff` needs `from`"),
            ("git-blame", &[], "`git-blame` needs `file`"),
            ("git-blame", &[("file", "a"), ("at", "^a")], "no range"),
            (
                "git-log",
                &[("count", "0")],
                "at least 1, at most 100000 as `count`",
            ),
        ] {
            let why = plan(id, given).unwrap_err();
            assert!(why.contains(wanted), "{why} / {wanted}");
        }
    }

    #[test]
    fn an_exit_code_is_explained() {
        for id in READS {
            let tool = get(id).unwrap();
            for (code, wanted) in [
                (0, "by itself"),
                (1, "failed"),
                (128, "gave up"),
                (129, "before 2.45"),
            ] {
                assert!(tool.means(code).unwrap().contains(wanted), "{id} {code}");
            }
        }
    }
}
