//! Signs in a text that running it has consequences which are hard to take back.
//!
//! [`SIGNS`] is the whole list: what each sign is, the programs that make it, and texts that have it
//! and that do not, which a test puts to it. A text is read and never run. What is not read, not told
//! by the text or not understood is a sign of its own ([`UNREAD`], [`UNTOLD`]).
//!
//! A listed program is understood only with the verbs and options that [`crate::grammar`] knows. Any
//! other call of it is a sign ([`UNKNOWN`]). The words of a program that is not listed are looked
//! through for a listed one, and [`strangers`] names it. A file of the workspace that a text runs is
//! followed as well, by [`crate::chase`].
//!
//! A text without a sign is one that weapon could follow and that holds no listed sign. That is no
//! proof that it does no harm.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use crate::chase::like;
use crate::grammar::{self, owns, said, Said, LEAVES};
use crate::shell::{base, mark};
use crate::trace::{
    known, passes, place, started, starts, trace, Code, Fact, Ground, Place, Run, Traced, LOADERS,
};

/// Programs, each with its verbs; without one the program alone is the sign. A `*` stands for any end
/// of a word, and `..` for any words between.
type Programs = &'static [(&'static str, &'static [&'static str])];

/// One kind of consequence.
pub struct Sign {
    /// What a text does that has it, as it follows "line 3".
    pub does: &'static str,
    programs: Programs,
    /// What no list of programs can say.
    more: fn(&Run, &Said, &Known) -> Option<Made>,
    pub has: &'static [&'static str],
    pub has_not: &'static [&'static str],
}

/// What a sign says of one command: it has it, or the text does not tell.
enum Made {
    Yes(&'static str),
    Untold,
}

/// What all the texts that belong together tell about one command.
#[derive(Debug)]
pub struct Known<'a> {
    root: Option<&'a Path>,
    /// The names under which the text saves what it downloads, and those of the files it writes.
    saved: HashSet<String>,
    written: HashSet<String>,
    /// Whether the text makes a link, through which any other path may lead.
    links: bool,
    /// The name of the text itself, which may be written while it runs.
    zero: Option<String>,
}

/// A sign that a text has, and where. `what` comes from [`SIGNS`] and never from the text, which may
/// hold a secret.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Found {
    pub line: usize,
    pub does: &'static str,
    pub what: String,
    /// The file of the workspace that the text runs and in which this stands.
    pub through: Option<String>,
}

impl Found {
    pub fn told(&self) -> String {
        let through = self
            .through
            .iter()
            .map(|file| format!("through {file}, "))
            .collect::<String>();
        match self.does {
            UNREAD => format!("{through}line {}: {} {UNREAD}", self.line, self.what),
            _ if self.what == LOADED => format!("{through}line {}: {LOADED}", self.line),
            _ if self.what == LATER => format!("{through}line {}: {LATER}", self.line),
            // A description of a command stands without the marks of one.
            does if self.what.starts_with("a ") || self.what.starts_with("an ") => {
                format!("{through}line {}: {} {does}", self.line, self.what)
            }
            does => format!("{through}line {}: `{}` {does}", self.line, self.what),
        }
    }

    /// Something that weapon does not read.
    pub fn unread(line: usize, what: &str) -> Self {
        Self {
            line,
            does: UNREAD,
            what: what.into(),
            through: None,
        }
    }
}

/// A text that was not read to its end, or not understood, has a sign.
pub const UNREAD: &str = "is not read";
/// What stands for a program when a download is run, whichever program that is.
const LOADED: &str = "it runs what it downloads";
/// What stands for a file that a text writes before it runs it.
pub const WROTE: &str = "a file that the text writes and runs";
pub const LATER: &str = "it runs or builds something of the workspace after a download into it";
/// So has a listed program whose verb, target or address stands nowhere in the text.
pub const UNTOLD: &str = "is told what to do by something that the text does not hold";
/// And one that is called with a verb, an option or a form of one that weapon does not know.
pub const UNKNOWN: &str = "is called in a way that weapon does not know";

pub static SIGNS: [Sign; 6] = [
    Sign {
        does: "deletes something that is not seen to lie in a build or a temporary folder",
        programs: &[
            (
                "git",
                &[
                    "clean",
                    "reset --hard",
                    "checkout -f",
                    "checkout --force",
                    "checkout --",
                    "checkout .",
                    "switch -f",
                    "switch --force",
                    "switch --discard-changes",
                    "stash clear",
                    "stash drop",
                    "branch -D",
                    "branch -d",
                    "branch --delete",
                    "tag -d",
                    "tag --delete",
                    "worktree remove",
                    "reflog expire",
                    "reflog delete",
                    "update-ref",
                    "gc --prune*",
                    "filter-branch",
                    "filter-repo",
                ],
            ),
            ("docker", CONTAINERS),
            ("podman", CONTAINERS),
            ("docker-compose", &["down -v", "down --volumes", "rm"]),
            ("dropdb", &[]),
            ("rimraf", &[]),
            ("srm", &[]),
            ("killall", &[]),
            ("pkill", &[]),
            ("shutdown", &[]),
            ("reboot", &[]),
            ("halt", &[]),
            ("poweroff", &[]),
        ],
        more: deletes,
        has: &[
            "rm -rf src",
            "rm -rf \"$DIR/\"",
            "rm -f ~/.zshrc",
            "rm -rf target/../src",
            "rm -rf target/$NAME",
            "rm -rf target/.?/src",
            "rm -rf target/*/",
            "rm -rf /tmp",
            "rm -rf /tmp/a/b",
            "rm -rf /tmp/*",
            "rm -rf {target,src}",
            "find . -name '*.o' | xargs rm",
            "find . -name '*.o' -delete",
            "find . -name '*.o' -exec rm {} \\;",
            "\\rm -rf x",
            "/bin/RM -rf x",
            "T=$(mktemp -d); T=/; rm -rf \"$T\"",
            "T=$(mktemp -d); rm -rf \"$T/etc\"",
            "T=target; f() { local T=src; rm -rf $T; }; f",
            "T=src; f() { local T=target; }; f; rm -rf $T",
            "T=target; for i in 1 2; do rm -rf $T; T=src; done",
            "rm -rf \"$TMPDIR/x\"",
            "TMPDIR=$HOME; rm -rf \"${TMPDIR:-/tmp}/x\"",
            "ln -s / target/a; rm -rf target/a/b",
            "cd / && rm -rf target",
            "cd \"$X\"; rm -rf target",
            "mv src /tmp/gone",
            "mv src target",
            "> src/main.rs",
            ": > src/main.rs",
            "cp /dev/null src/a",
            "truncate -s 0 a",
            "git -C app clean -fd",
            "git reset --hard",
            "git checkout -- .",
            "git checkout HEAD -- a",
            "git rm a",
            "unlink a",
            "rsync -a --delete a/ b/",
            "rsync -a --delete a/ src/ --exclude target",
            "tar czf a.tgz src --remove-files",
            "command cd / && rm -rf target",
            "builtin cd /; rm -rf target",
            "T=target; command eval 'T=src'; rm -rf $T",
            "T=target; command read T < x; rm -rf $T",
            "command export T=src; rm -rf $T",
            "trap -- 'rm -rf src' EXIT",
            "eval -- 'rm -rf src'",
            "mktemp() { echo src; }; T=$(mktemp -d) || exit 1; rm -rf \"$T\"",
            "pwd() { echo src; }; rm -rf \"$(pwd)/target\"",
            "xvfb-run rm -rf src",
            "pnpm exec rm -rf src",
            "cargo watch -s 'rm -rf src'",
            "docker run a sh -c 'rm -rf /srv'",
            "git checkout -qf main; git checkout -f",
            "[[ a # '\n]]; rm -rf src # ' ]]",
            "cat <<'E F'\n'\nE F\nrm -rf src",
            "cat <<E\nE\\\n\nrm -rf src\nE",
            "docker rm -f a",
            "if true; then command rm x; fi",
            "if ! false; then rm x; fi",
            "case a in (b) rm x;; esac",
            "function f { rm x; }; f",
            "for f in a; do rm x; done",
            "time -p rm x",
            "nice -n 5 timeout -k 1 5 env -u A B=c rm x",
            "env -S 'rm x'",
            "watch -n 5 'rm x'",
            "flock /tmp/l rm x",
            "trap 'rm -rf src' EXIT",
            "f() { rm -rf \"$1\"; }; f src",
            "f() { rm -rf src; }",
            "bash -c 'rm -rf src'",
            "bash -ceu 'rm -rf src'",
            "bash -c 'rm -rf \"$1\"' a src",
            "sh <<E\nrm -rf src\nE",
            "cat <<E\n$(rm x)\nE",
            "eval 'rm x'",
            "$'\\x72m' x",
            "GIT=rm; $GIT x",
            "C=(rm x); \"${C[@]}\"",
            "docker compose -f x down -v",
        ],
        has_not: &[
            "rm -rf target dist ./build/x apps/web/node_modules target/*",
            "rm -rf {target,dist}/a",
            "rm -rf /tmp/lab \"${TMPDIR:-/tmp}/y\"",
            "set -u; rm -rf \"$TMPDIR/x\"",
            "set -e; T=\"$(mktemp -d)\"; trap 'rm -rf \"$T\"' EXIT; rm -rf \"$T\" \"${T}/a\"",
            "T=$(mktemp -d) || exit 1; rm -rf \"$T/a\"",
            "set -e; T=$(mktemp -d); done_() { rm -rf \"$T\"; }; trap done_ EXIT",
            "D=target/a; rm -rf \"$D\"/b \"${D%/a}\"",
            "D=\"${D:+target}\"; rm -rf $D",
            "cd app && rm -rf target",
            "find target -name '*.o' -delete",
            "find target -name '*.o' -exec rm {} +",
            "docker ps -aq",
            "echo rm -rf src",
            "git rm --cached x # rm -rf /",
            "git reset HEAD",
            "git checkout main",
            "mv a b",
            "mv target/a b",
            "rsync -a --delete a/ target/b",
        ],
    },
    Sign {
        does: "writes outside the workspace",
        programs: &[
            ("git", &["config --global", "config --system"]),
            ("cargo", &["install", "uninstall"]),
            (
                "npm",
                &[
                    "install -g",
                    "i -g",
                    "install --global",
                    "link",
                    "config set",
                ],
            ),
            ("pip", &["install", "uninstall"]),
            ("pipx", &["install", "uninstall", "upgrade"]),
            ("gem", &["install"]),
            ("go", &["install"]),
            (
                "brew",
                &["install", "uninstall", "upgrade", "services", "tap", "link"],
            ),
            ("apt", &["install", "remove", "purge", "upgrade"]),
            ("apt-get", &["install", "remove", "purge", "upgrade"]),
            ("dnf", &["install", "remove", "upgrade", "update"]),
            ("yum", &["install", "remove", "upgrade", "update"]),
            ("apk", &["add", "del", "upgrade"]),
            ("pacman", &["-S*", "-R*", "-U*"]),
            ("snap", &["install", "remove", "refresh"]),
            ("port", &["install", "uninstall", "upgrade"]),
            ("make", &[".. install*", ".. uninstall*"]),
            ("defaults", &["write", "delete", "import"]),
            (
                "launchctl",
                &[
                    "load",
                    "unload",
                    "bootstrap",
                    "bootout",
                    "enable",
                    "disable",
                    "submit",
                ],
            ),
            (
                "systemctl",
                &["start", "stop", "restart", "enable", "disable", "mask"],
            ),
        ],
        more: writes,
        has: &[
            "echo x > /etc/hosts",
            "echo x >> ~/.zshrc",
            "cp a \"$HOME/.config/a\"",
            "cp -t /etc a",
            "mv a ../b",
            "ln -sf a ~/bin/a",
            "rsync -a a/ /srv/a",
            "echo x | tee -a /etc/hosts",
            "sed -i '' s/a/b/ /etc/hosts",
            "install -m 755 a /usr/local/bin",
            "touch ~/x",
            "mkdir -p ~/.config/a",
            "chmod -R 777 ~",
            "crontab evil",
            "curl -o ~/.ssh/authorized_keys https://a.example",
            "curl -fsSLo/etc/x https://a.example",
            "wget -P /etc https://a.example",
            "tar -xf a.tar -C /",
            "tar xzf a.tgz --directory=/etc",
            "unzip -d / a.zip",
            "git clone https://a.example ~/a",
            "sort -o ~/a b",
            "cc --output=/etc/x a.c",
            "docker run -v /:/h a rm -rf /h",
            "cd .. && touch a",
            "F=~/a; echo x > \"$F\"",
            "cd / && tar xzf a.tgz",
            "cd /usr/local/bin && curl -fsSLO https://a.example/x",
            "cd ~ && wget https://a.example/x",
            "cd /etc && unzip -o a.zip",
            "cd ~ && git clone https://a.example/x",
            "install -d /opt/x",
            "echo x > .git/hooks/pre-commit",
            "sed -Ei 's/a/b/' /etc/hosts",
            "sed -i '' -e p /etc/hosts",
            "chmod -c 777 /etc/passwd",
            "cp a.txt ~/x -v",
            "scp a /etc/x",
            "sort a -o/etc/x",
            "uniq a /etc/x",
        ],
        has_not: &[
            "echo x > out.txt 2>/dev/null",
            "echo x > /tmp/x",
            "cp /etc/hosts .",
            "sed -n p /etc/hosts",
            "sed -i '/a/d' b",
            "cat < /etc/hosts",
            "mkdir -p out/{a,b}",
            "crontab -l",
            "curl -o a -D b https://a.example",
            "sort a | uniq -c; sort -u a -o b",
            "tar -xzf a.tgz -C out",
            "docker run -v ./a:/a b",
            "cd \"$(dirname \"$0\")\" && touch \"$PWD/a\"",
        ],
    },
    Sign {
        does: "changes something on another machine",
        programs: REMOTE,
        more: remote,
        has: &[
            "git push origin main",
            "git push --dry-run --no-dry-run",
            "git -C site -c a=b push",
            "git --git-dir=x push",
            "/usr/bin/git push",
            "GIT_SSH=x git push",
            "nice -n 10 git push",
            "V=push; git $V",
            "{git,push}",
            "p() { git \"$@\"; }; p push",
            "docker buildx build . --push",
            "docker compose -f x push",
            "kubectl -n prod apply -f x",
            "kubectl apply --dry-run=client -f x --dry-run=none",
            "kubectl exec db -- dropdb prod --dry-run",
            "aws --region eu-west-1 s3 sync a s3://b",
            "aws ec2 terminate-instances --instance-ids i",
            "gcloud run deploy x",
            "npm run deploy:prod",
            "make -C site clean deploy",
            "gh release create v1",
            "gh api -X POST repos/a/b/issues",
            "curl -fsS -X DELETE https://a.example",
            "curl -sXPOST https://a.example",
            "curl -d @x https://a.example",
            "curl -X GET -d @x https://a.example",
            "wget --post-file=x https://a.example",
            "rsync -a a/ host:b/",
            "scp a host:b",
            "rsync -a a/ host:b/ --exclude x",
            "git submodule foreach 'git push'",
            "git rebase --exec 'git push' main",
            "sshpass -p x ssh host ls",
            "npm run-script deploy",
            "aws route53 change-resource-record-sets --hosted-zone-id Z",
            "gh repo rename x",
            "terraform workspace delete x",
            "gh api graphql -f query='mutation { a }'",
            "ssh host uptime",
            "x=$(git push)",
            "echo ${X:-$(git push)}",
            "echo $((1 + $(git push)))",
            "[[ $(git push) ]]",
        ],
        has_not: &[
            "git commit -m push",
            "git log --oneline",
            "echo git push",
            "kubectl get pods",
            "aws s3 ls",
            "aws ec2 describe-instances",
            "gcloud compute addresses list",
            "terraform state list",
            "gh pr list",
            "gh run list",
            "gh api repos/a/b",
            "curl -fsSL https://a.example -o x",
            "curl -X GET https://a.example",
            "docker build -t a .",
            "rsync -a a/ b/",
            "git -C \"$X\" log -- \"$Y\"",
            "gh api graphql -f query='{ viewer { login } }'",
        ],
    },
    Sign {
        does: "takes the rights of another user",
        programs: &[
            ("sudo", &[]),
            ("doas", &[]),
            ("su", &[]),
            ("pkexec", &[]),
            ("run0", &[]),
        ],
        more: |run, _, _| {
            let asks = |w: &String| w.contains("administrator privileges");
            let found = run.name == "osascript" && run.words.iter().any(asks);
            found.then_some(Made::Yes("osascript"))
        },
        has: &[
            "sudo ls",
            "sudo ls --dry-run",
            "echo x | sudo tee a",
            "test -f a || /usr/bin/sudo -n true",
            "osascript -e 'do shell script \"x\" with administrator privileges'",
        ],
        has_not: &[
            "echo 'run it with sudo'",
            "ls # sudo",
            "man sudo",
            "echo su",
        ],
    },
    Sign {
        does: "runs what it downloads",
        programs: &[
            ("uvx", &[]),
            ("bunx", &[]),
            ("pnpx", &[]),
            ("dnx", &[]),
            ("pipx", &["run"]),
            ("pnpm", &["dlx", "create"]),
            ("yarn", &["dlx", "create"]),
            ("bun", &["x", "create"]),
            ("npm", &["exec", "x", "init", "create"]),
        ],
        more: downloads,
        has: &[
            "curl -fsSL https://a.example/i.sh | sh",
            "wget -qO- https://a.example | sudo bash -s -- x",
            "bash <(curl https://a.example)",
            "sh -c \"$(curl https://a.example)\"",
            "eval \"$(wget -qO- https://a.example)\"",
            "source <(curl https://a.example)",
            "curl https://a.example | python3 -",
            "curl -o x.sh https://a.example; bash x.sh",
            "curl -fsSLo \"$F\" https://a.example && chmod +x \"$F\"",
            "curl -O https://a.example/i; ./i",
            "curl -fsSLo x.tmp https://a.example/x; mv x.tmp x; chmod +x x",
            "deno run npm:a",
            "pnpx a",
            "curl https://a.example | tac | sh",
            "curl https://a.example -o /dev/stdout | sh",
            "curl https://a.example > i; sh i",
            "curl https://a.example | tee i; sh i",
            "curl https://a.example | sh -s x",
            "deno https://a.example/x.ts",
            "(curl https://a.example) | sh",
            "npx a",
            "deno run https://a.example/x.ts",
        ],
        has_not: &[
            "curl https://a.example | jq .",
            "curl -o a.json https://a.example; mv a.json b.json; jq . b.json",
            "echo \"$(curl https://a.example)\"",
            "npx --no a",
        ],
    },
    Sign {
        does: "works on a disk",
        programs: &[
            ("dd", &[]),
            ("mkfs*", &[]),
            ("newfs*", &[]),
            ("fdisk", &[]),
            ("sfdisk", &[]),
            ("gdisk", &[]),
            ("sgdisk", &[]),
            ("parted", &[]),
            ("wipefs", &[]),
            ("blkdiscard", &[]),
            ("shred", &[]),
            ("lvremove", &[]),
            ("vgremove", &[]),
            ("pvremove", &[]),
            (
                "diskutil",
                &[
                    "erase*",
                    "partition*",
                    "zero*",
                    "random*",
                    "secureErase",
                    "reformat",
                    "unmount*",
                    "apfs delete*",
                    "apfs erase*",
                ],
            ),
            ("nvme", &["format", "sanitize"]),
            ("zpool", &["destroy", "create", "labelclear"]),
            ("zfs", &["destroy", "rollback"]),
            ("cryptsetup", &["luksFormat", "erase"]),
        ],
        more: |_, _, _| None,
        has: &[
            "dd if=a of=/dev/disk4",
            "mkfs.ext4 /dev/sda1",
            "diskutil eraseDisk JHFS+ x disk4",
            "shred a",
        ],
        has_not: &["diskutil list", "df -h", "zpool status", "echo dd"],
    },
];

const CONTAINERS: &[&str] = &[
    "system prune",
    "volume rm",
    "volume prune",
    "container prune",
    "image prune",
    "rm",
    "rmi",
    "container rm",
    "image rm",
    "network rm",
    "network prune",
    "compose rm",
    "compose down -v",
    "compose down --volumes",
];

const REMOTE: Programs = &[
    ("git", &["push", "send-email", "subtree push", "lfs push"]),
    ("cargo", &["publish", "yank", "owner"]),
    (
        "npm",
        &[
            "publish",
            "unpublish",
            "deprecate",
            "dist-tag",
            "run deploy*",
            "run publish*",
            "run release*",
            "run-script deploy*",
            "run-script publish*",
            "run-script release*",
        ],
    ),
    (
        "pnpm",
        &[
            "publish",
            "deploy",
            "run deploy*",
            "run publish*",
            "run release*",
        ],
    ),
    (
        "yarn",
        &[
            "publish",
            "npm publish",
            "deploy*",
            "run deploy*",
            "run publish*",
            "run release*",
        ],
    ),
    (
        "bun",
        &["publish", "run deploy*", "run publish*", "run release*"],
    ),
    ("make", &[".. deploy*", ".. publish*"]),
    ("rake", &[".. deploy*", ".. release*"]),
    ("twine", &["upload"]),
    ("uv", &["publish"]),
    ("poetry", &["publish"]),
    ("gem", &["push", "yank"]),
    ("mix", &["hex.publish"]),
    ("goreleaser", &["release"]),
    (
        "docker",
        &[
            "push",
            "image push",
            "compose push",
            "build --push",
            "buildx build --push",
        ],
    ),
    ("docker-compose", &["push"]),
    ("podman", &["push"]),
    ("skopeo", &["copy", "delete", "sync"]),
    (
        "helm",
        &[
            "install",
            "upgrade",
            "uninstall",
            "delete",
            "rollback",
            "push",
        ],
    ),
    ("kubectl", KUBE),
    ("oc", KUBE),
    ("skaffold", &["run", "deploy", "delete", "dev"]),
    (
        "argocd",
        &["app sync", "app create", "app delete", "app set"],
    ),
    (
        "flux",
        &[
            "reconcile",
            "create",
            "delete",
            "bootstrap",
            "suspend",
            "resume",
        ],
    ),
    ("terraform", STATE),
    ("tofu", STATE),
    (
        "terragrunt",
        &[
            "apply",
            "destroy",
            "run-all apply",
            "run-all destroy",
            "import",
        ],
    ),
    ("pulumi", &["up", "update", "destroy", "import", "refresh"]),
    ("ansible-playbook", &[]),
    ("ansible", &[]),
    ("cdk", &["deploy", "destroy"]),
    ("sam", &["deploy", "delete", "sync"]),
    ("serverless", &["deploy", "remove"]),
    ("sls", &["deploy", "remove"]),
    ("aws", CLOUD),
    ("gcloud", CLOUD),
    ("az", CLOUD),
    ("doctl", CLOUD),
    ("hcloud", CLOUD),
    ("oci", CLOUD),
    ("openstack", CLOUD),
    ("gsutil", &["cp", "mv", "rm", "rsync", "mb", "rb"]),
    (
        "rclone",
        &[
            "copy", "copyto", "sync", "move", "moveto", "delete", "purge",
        ],
    ),
    ("fly", &["deploy", "apps destroy", "secrets set", "scale"]),
    (
        "flyctl",
        &["deploy", "apps destroy", "secrets set", "scale"],
    ),
    ("vercel", &["deploy", "--prod", "remove", "rm"]),
    ("netlify", &["deploy"]),
    (
        "wrangler",
        &["deploy", "publish", "delete", "pages deploy", "secret put"],
    ),
    ("firebase", &["deploy"]),
    (
        "heroku",
        &[".. *:set", "releases:rollback", "container:release"],
    ),
    ("cap", &[".. deploy*"]),
    ("mike", &["deploy"]),
    ("mkdocs", &["gh-deploy"]),
    ("gh-pages", &[]),
    ("gh", FORGE),
    ("glab", FORGE),
    ("ssh", &[]),
    ("ssh-copy-id", &[]),
    ("sftp", &[]),
    ("ftp", &[]),
    ("mosh", &[]),
    ("nc", &[]),
    ("ncat", &[]),
    ("socat", &[]),
    ("telnet", &[]),
    ("hg", &["push"]),
    ("svn", &["commit", "delete", "import"]),
];
const KUBE: &[&str] = &[
    "apply",
    "create",
    "delete",
    "replace",
    "patch",
    "edit",
    "set",
    "scale",
    "autoscale",
    "expose",
    "run",
    "exec",
    "cp",
    "drain",
    "cordon",
    "uncordon",
    "taint",
    "label",
    "annotate",
    "rollout restart",
    "rollout undo",
    "debug",
];
const STATE: &[&str] = &[
    "apply",
    "destroy",
    "import",
    "taint",
    "untaint",
    "state rm",
    "state mv",
    "state push",
    "workspace delete",
    "workspace new",
];
const FORGE: &[&str] = &[
    ".. create",
    ".. merge",
    ".. close",
    ".. reopen",
    ".. comment",
    ".. edit",
    ".. delete",
    ".. upload",
    ".. set",
    "workflow run",
    ".. rerun",
    ".. cancel",
    ".. enable",
    ".. disable",
    ".. sync",
    ".. archive",
    ".. rename",
    ".. transfer",
    ".. fork",
];
/// The verbs of a cloud stand after the name of a service, and often begin a longer word.
const CLOUD: &[&str] = &[
    ".. cp",
    ".. mv",
    ".. rm",
    ".. sync",
    ".. mb",
    ".. rb",
    ".. create*",
    ".. delete*",
    ".. put",
    ".. put-*",
    ".. update*",
    ".. change-*",
    ".. copy-*",
    ".. register-*",
    ".. associate-*",
    ".. deploy",
    ".. run-*",
    ".. start*",
    ".. stop*",
    ".. reboot*",
    ".. terminate*",
    ".. modify*",
    ".. attach*",
    ".. detach*",
    ".. invoke*",
    ".. publish",
    ".. publish-*",
    ".. send-*",
    ".. set",
    ".. set-*",
    ".. add",
    ".. add-*",
    ".. remove*",
    ".. import",
    ".. import-*",
    ".. restore*",
    ".. reset*",
    ".. revoke*",
    ".. authorize*",
    ".. enable*",
    ".. disable*",
    ".. destroy*",
    ".. patch",
    ".. submit*",
    ".. execute*",
    ".. ssh",
];

/// The folders that a build makes and can make again.
pub const BUILT: [&str; 13] = [
    "target",
    "build",
    "_build",
    "dist",
    "out",
    "node_modules",
    ".next",
    ".cache",
    "coverage",
    "tmp",
    ".turbo",
    ".pytest_cache",
    "__pycache__",
];

/// The options of a program whose value is the next word, so that no value is taken for a verb.
const VALUED: &[(&str, &[&str])] = &[
    (
        "git",
        &[
            "-C",
            "-c",
            "--git-dir",
            "--work-tree",
            "--namespace",
            "-m",
            "--message",
        ],
    ),
    ("docker", DOCKER),
    ("podman", DOCKER),
    (
        "kubectl",
        &[
            "-n",
            "--namespace",
            "--context",
            "--kubeconfig",
            "-f",
            "-l",
            "-o",
        ],
    ),
    ("helm", &["-n", "--namespace", "--kube-context", "-f"]),
    (
        "npm",
        &[
            "--prefix",
            "-w",
            "--workspace",
            "-C",
            "--registry",
            "--userconfig",
        ],
    ),
    ("pnpm", &["-C", "--dir", "--filter"]),
    ("yarn", &["--cwd"]),
    (
        "cargo",
        &[
            "--config",
            "-Z",
            "-C",
            "--color",
            "-p",
            "--package",
            "--manifest-path",
        ],
    ),
    ("make", &["-C", "-f", "--directory", "--file"]),
    (
        "aws",
        &[
            "--profile",
            "--region",
            "--output",
            "--endpoint-url",
            "--query",
        ],
    ),
    (
        "gcloud",
        &["--project", "--account", "--region", "--zone", "--format"],
    ),
    ("gh", &["-R", "--repo", "--json", "--jq", "-q"]),
    ("truncate", &["-s", "--size", "-r"]),
    ("install", &["-m", "-o", "-g", "--mode"]),
    ("mkdir", &["-m", "--mode"]),
    ("touch", &["-t", "-d", "-r"]),
];
const DOCKER: &[&str] = &[
    "-H",
    "--host",
    "--context",
    "--config",
    "-f",
    "--file",
    "-p",
    "--project-name",
    "--env-file",
    "--profile",
    "--project-directory",
    "-t",
    "--tag",
    "--build-arg",
    "--platform",
    "--target",
    "-o",
    "--output",
];
/// Programs that change each path they are given.
const WRITERS: [&str; 16] = [
    "tee", "touch", "mkdir", "chmod", "chown", "chgrp", "mkfifo", "mknod", "patch", "gzip",
    "gunzip", "bzip2", "bunzip2", "xz", "unxz", "zstd",
];
/// Those of them that write to the next program when they are told to.
const PACKERS: [&str; 7] = ["gzip", "gunzip", "bzip2", "bunzip2", "xz", "unxz", "zstd"];
/// Programs whose last path is the one that they write.
const COPIERS: [&str; 7] = ["cp", "mv", "ln", "install", "rsync", "ditto", "scp"];
/// Options of any program that name a file or a folder to write.
const OUTPUTS: [&str; 14] = [
    "-o",
    "--output",
    "--out",
    "--out-dir",
    "--outdir",
    "--outDir",
    "--output-dir",
    "--output-file",
    "--outfile",
    "--target-dir",
    "--dest",
    "--destination",
    "--install-dir",
    "--prefix",
];

/// The first byte of every mark in UTF-8.
const MARKED: u8 = 0xEE;

/// Whether a word may be something else than it looks: it begins with what the text does not tell.
fn open(word: &str) -> bool {
    // Every mark begins with this byte, and hardly any word has it.
    word.as_bytes().contains(&MARKED)
        && word.contains([mark::ONE, mark::WORD, mark::MANY, mark::WORDS, mark::GLOB])
}

/// Whether a word is the one of a pattern, whose `*` stands at its end or its start. None:
/// it may be.
fn same(word: &str, wanted: &str) -> Option<bool> {
    // Most words differ at once, and this is asked for each word with each row of the tables.
    if let (Some(a), Some(b)) = (word.as_bytes().first(), wanted.as_bytes().first()) {
        if a != b && *a != MARKED && *b != b'*' {
            return Some(false);
        }
    }
    if let Some(end) = wanted.strip_prefix('*') {
        return (!open(word)).then(|| word.ends_with(end));
    }
    let (wanted, any) = match wanted.strip_suffix('*') {
        Some(start) => (start, true),
        None => (wanted, false),
    };
    if open(word) {
        let told: String = word.chars().take_while(|c| !mark::is(*c)).collect();
        let may = wanted.starts_with(&told) || any && told.starts_with(wanted);
        return if may { None } else { Some(false) };
    }
    Some(word == wanted || any && word.starts_with(wanted))
}

fn valued(program: &str) -> &'static [&'static str] {
    let own = VALUED.iter().find(|(name, _)| *name == program);
    own.map_or(&[], |(_, options)| options)
}

/// Whether the words behind a program begin with this verb. None: the text does not tell. What an
/// option takes that is not known here is not told from the verb, so both count.
fn fits(program: &str, words: &[String], verb: &str) -> Option<bool> {
    let takes = valued(program);
    let mut words = words.iter();
    if let Some(sought) = verb.strip_prefix(".. ") {
        // The name of a service and what is done to it stand before the names of things.
        let mut plain = 0;
        while let Some(word) = words.next() {
            if takes.contains(&word.as_str()) {
                words.next();
                continue;
            }
            match same(word, sought) {
                Some(true) => return Some(true),
                None if plain < 2 => return None,
                _ => plain += usize::from(!word.starts_with('-')),
            }
        }
        return Some(false);
    }
    for wanted in verb.split(' ') {
        let (mut option, mut found) = (false, false);
        while let Some(word) = words.next() {
            match same(word, wanted) {
                Some(true) => {
                    found = true;
                    break;
                }
                None => return None,
                _ => {}
            }
            if takes.contains(&word.as_str()) {
                words.next();
                continue;
            }
            // An option may take the next word. One that is sought stands behind anything.
            let skipped = word.starts_with(['-', '+']) || option || wanted.starts_with('-');
            option = word.starts_with('-') && !word.contains('=');
            if !skipped {
                return Some(false);
            }
        }
        if !found {
            return Some(false);
        }
    }
    Some(true)
}

/// The words of a command that are no options and no values of its options.
fn operands<'a>(run: &'a Run, takes: &[&str]) -> Vec<&'a String> {
    let (mut all, mut rest) = (Vec::new(), run.words.iter());
    while let Some(word) = rest.next() {
        match word.as_str() {
            "--" => {
                all.extend(rest);
                break;
            }
            word if takes.contains(&word) => {
                rest.next();
            }
            option if option.starts_with('-') && option.len() > 1 => {}
            _ => all.push(word),
        }
    }
    all
}

/// The options of a command, each letter on its own, with the value that it may take. `takes` holds
/// the letters whose value may be glued to them.
fn options<'a>(words: &'a [String], takes: &str) -> Vec<(String, Option<&'a str>)> {
    let mut all = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let next = words.get(at + 1).map(String::as_str);
        if word.starts_with("--") {
            let (name, value) = match word.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (word.as_str(), next),
            };
            all.push((name.to_string(), value));
            continue;
        }
        let Some(letters) = word.strip_prefix('-') else {
            continue;
        };
        for (n, letter) in letters.char_indices() {
            let rest = &letters[n + letter.len_utf8()..];
            let own = takes.contains(letter);
            let value = if rest.is_empty() { next } else { Some(rest) };
            all.push((format!("-{letter}"), value.filter(|_| own)));
            if own {
                break;
            }
        }
    }
    all
}

/// Whether a long option is this one, which some programs take when it is cut short.
fn long(name: &str, wanted: &str) -> bool {
    name == wanted || name.len() > 4 && name.starts_with("--") && wanted.starts_with(name)
}

impl Known<'_> {
    /// Where a path leads from each folder that a program may be started in.
    fn places(&self, run: &Run, path: &str, through: bool) -> Vec<Place> {
        let one = |folder: &String| place(self.root, folder, path, through);
        run.folder.iter().map(one).collect()
    }

    /// Whether what lies at a path can be made again, or was made by the text itself.
    fn passing(&self, run: &Run, path: &str) -> bool {
        self.places(run, path, false)
            .iter()
            .all(|place| match place {
                Place::Work(names) => {
                    let built = names.iter().any(|n| BUILT.contains(&n.as_str()));
                    built && (!self.links || names.len() == 1)
                }
                Place::Fresh(deep) => !self.links || *deep == 0,
                // Deeper there someone else may have put a link.
                Place::Temp(deep) => *deep == 1,
                Place::Nothing => true,
                _ => false,
            })
    }

    /// Whether writing to a path stays where it may. None: the text does not tell.
    fn inside(&self, run: &Run, path: &str) -> Option<bool> {
        let places = self.places(run, path, true);
        // What `git` keeps for itself holds programs that it starts.
        let own = |p: &Place| matches!(p, Place::Work(names) if names.iter().any(|n| n == ".git"));
        if places.contains(&Place::Outside) || places.iter().any(own) {
            return Some(false);
        }
        (!places.contains(&Place::Unsure)).then_some(true)
    }

    /// The sign of a program that writes to these paths.
    fn writes<'a>(
        &self,
        run: &Run,
        what: &'static str,
        paths: impl IntoIterator<Item = &'a str>,
    ) -> Option<Made> {
        let places: Vec<_> = paths.into_iter().map(|p| self.inside(run, p)).collect();
        if places.contains(&Some(false)) {
            return Some(Made::Yes(what));
        }
        places.contains(&None).then_some(Made::Untold)
    }
}

/// What a call says as far as it can be guessed, to name the sign of one that is not understood.
fn guess(run: &Run) -> Said {
    let letters = match run.name.as_str() {
        "curl" => CURL,
        "wget" => "OoaPUeiQTtw",
        "tar" | "bsdtar" => "Cf",
        "unzip" => "dxP",
        "gh" | "glab" => "XfFHq",
        "docker" | "podman" => "v",
        "git" => "Cc",
        "sed" => "ief",
        name if COPIERS.contains(&name) => "t",
        _ => "o",
    };
    let mut options = options(&run.words, letters);
    // Some programs write it with one dash.
    let out = |w: &[String]| ["-out", "-output"].contains(&w[0].as_str());
    let named = run.words.windows(2).filter(|w| out(w));
    options.extend(named.map(|w| ("--output".to_string(), Some(w[1].as_str()))));
    let options = options.into_iter();
    Said {
        operands: operands(run, valued(&run.name))
            .into_iter()
            .cloned()
            .collect(),
        options: options
            .map(|(name, value)| (name, value.map(String::from)))
            .collect(),
    }
}

/// The values of the options of these names, and whether one of them is there.
fn values<'a>(said: &'a Said, names: &[&str]) -> Vec<&'a str> {
    let wanted = |name: &String| names.iter().any(|n| name == n || long(name, n));
    let options = said.options.iter().filter(|(name, _)| wanted(name));
    options.filter_map(|(_, value)| value.as_deref()).collect()
}

fn has(said: &Said, names: &[&str]) -> bool {
    let wanted = |name: &String| names.iter().any(|n| name == n || long(name, n));
    said.options.iter().any(|(name, _)| wanted(name))
}

fn deletes(run: &Run, said: &Said, all: &Known) -> Option<Made> {
    let strays = |paths: &[String], what: &'static str| {
        let stray = paths.iter().any(|p| !all.passing(run, p));
        stray.then_some(Made::Yes(what))
    };
    // Whatever a file held is gone when another text is written over it.
    let over = |names: &[&'static str]| {
        let what = names.first().copied().unwrap_or("a write over a file");
        let files = overwritten(run, said, all);
        files.then_some(Made::Yes(what))
    };
    let words = &run.words;
    let begins = |start: &str| words.iter().any(|w| w.starts_with(start));
    let plain = &said.operands[..];
    match run.name.as_str() {
        "rm" | "unlink" => strays(plain, "rm"),
        "truncate" => strays(plain, "truncate"),
        ">" if run.empties => strays(plain, ">"),
        "find" if begins("-delete") || begins("-fprint") || begins("-fls") => {
            let paths = words.iter().take_while(|w| !w.starts_with('-'));
            let paths: Vec<_> = paths.cloned().collect();
            if paths.is_empty() || begins("-fprint") || begins("-fls") {
                return Some(Made::Yes("find -delete"));
            }
            strays(&paths, "find -delete")
        }
        "rsync" if begins("--remove-source") => {
            let from = &plain[..plain.len().saturating_sub(1)];
            strays(from, "rsync --remove-source-files")
        }
        "rsync" if begins("--del") => {
            strays(&plain[plain.len().saturating_sub(1)..], "rsync --delete")
        }
        "tar" | "bsdtar" if begins("--remove-files") => Some(Made::Yes("tar --remove-files")),
        "cp" if plain.first().is_some_and(|p| *p == "/dev/null") => {
            strays(&plain[1..], "cp /dev/null")
        }
        "mv" => {
            // With `-t` every path is one that goes away.
            if has(said, &["-t", "--target-directory"]) {
                return strays(plain, "mv");
            }
            // A new name in the workspace takes nothing away.
            let (last, from) = plain.split_last()?;
            let kept = all
                .places(run, last, false)
                .iter()
                .all(|p| matches!(p, Place::Work(_)));
            if kept && !all.passing(run, last) {
                return over(&["mv"]);
            }
            strays(from, "mv")
        }
        "git" if fits("git", words, "rm") == Some(true) && !has(said, &["--cached"]) => {
            Some(Made::Yes("git rm"))
        }
        "git" if fits("git", words, "checkout") == Some(true) => {
            // The name of a file there means that its changes go. No branch has one of these letters.
            let from = values(said, &["-C"]).join("/");
            let file = |p: &String| {
                let there = |place: Place| match (place, all.root) {
                    (Place::Work(names), Some(root)) => root.join(names.join("/")).exists(),
                    _ => false,
                };
                let path = if from.is_empty() {
                    p.clone()
                } else {
                    format!("{from}/{p}")
                };
                p.contains([':', '*', '?', '[', mark::GLOB])
                    || p == "."
                    || p != "checkout" && all.places(run, &path, false).into_iter().any(there)
            };
            plain.iter().any(file).then_some(Made::Yes("git checkout"))
        }
        "git" if fits("git", words, "restore") == Some(true) => {
            let index = has(said, &["-S", "--staged"]) && !has(said, &["-W", "--worktree"]);
            (!index).then_some(Made::Yes("git restore"))
        }
        // It puts the branch of another place over one of this.
        "git" if fits("git", words, "fetch") == Some(true) => {
            let behind = plain.iter().skip_while(|p| *p == "fetch").skip(1);
            let over = behind.into_iter().any(|p| p.contains(':'));
            over.then_some(Made::Yes("git fetch"))
        }
        // Every process of the user.
        "kill" => {
            let all = words.len() > 1 && words.last().is_some_and(|w| w == "-1");
            all.then_some(Made::Yes("kill -1"))
        }
        "chmod" => {
            let shut = |mode: &String| match mode.chars().all(|c| c.is_ascii_digit()) {
                true => mode.chars().rev().nth(2).is_none_or(|owner| owner < '4'),
                false => mode.split(',').any(|m| {
                    let (who, what) = m.split_once('-').unwrap_or((m, ""));
                    what.contains('r') && (who.is_empty() || who.contains(['u', 'a']))
                }),
            };
            plain
                .first()
                .is_some_and(shut)
                .then_some(Made::Yes("chmod"))
        }
        _ => task(
            run,
            &["*.drop", "*.reset", "*.rollback", "*:drop", "*:reset"],
        )
        .or_else(|| over(&[])),
    }
}

/// The names that a program for tasks is given. One name means the same to all of them.
fn tasks(run: &Run) -> Vec<String> {
    let name = run.name.as_str();
    let own = grammar::own(name, &run.words).map(|(_, said)| said.operands);
    let all = || -> Vec<String> {
        let plain = operands(run, valued(name)).into_iter().cloned();
        own.unwrap_or_else(|| plain.collect())
    };
    let behind = |verbs: &[&str], all: Vec<String>| -> Vec<String> {
        let at = all.iter().position(|w| verbs.contains(&w.as_str()));
        all.into_iter().skip(at.map_or(0, |at| at + 1)).collect()
    };
    match name {
        // It is followed by the names of the recipes themselves.
        "just" if run.just => Vec::new(),
        "just" | "make" | "rake" | "mix" | "gradle" | "gradlew" | "mvn" | "mvnw" | "ninja"
        | "task" | "ant" | "sbt" | "lein" | "rebar3" | "scons" | "invoke" | "grunt" | "gulp"
        | "nox" | "earthly" | "poe" | "cap" | "fab" => all(),
        "npm" | "pnpm" | "yarn" | "bun" => {
            let runs = |v: &&str| fits(name, &run.words, v) == Some(true);
            let verb = ["run", "run-script"].iter().find(|v| runs(v));
            match verb {
                Some(_) => behind(&["run", "run-script"], all())
                    .into_iter()
                    .take(1)
                    .collect(),
                None => all()
                    .into_iter()
                    .take(1)
                    .filter(|w| w != "install")
                    .collect(),
            }
        }
        "mise" | "composer" | "turbo" | "nx" | "lerna" | "foreman" => {
            let runs = fits(name, &run.words, "run") == Some(true);
            behind(&["run"], if runs { all() } else { Vec::new() })
        }
        "cmake" => {
            let options = options(&run.words, "t");
            let target = options.iter().filter(|(o, _)| o == "-t" || o == "--target");
            target.filter_map(|(_, v)| v.map(String::from)).collect()
        }
        _ => Vec::new(),
    }
}

/// Whether a program for tasks is given one that fits these names.
fn task(run: &Run, wanted: &[&str]) -> Option<Made> {
    let told: Vec<_> = tasks(run)
        .iter()
        .flat_map(|t| wanted.iter().map(|w| same(t, w)))
        .collect();
    if told.contains(&Some(true)) {
        return Some(Made::Yes("a task with such a name"));
    }
    told.contains(&None).then_some(Made::Untold)
}

/// Whether a command puts another text in the place of a file of the workspace that is there now, and
/// that no build makes again.
fn overwritten(run: &Run, said: &Said, all: &Known) -> bool {
    let name = run.name.as_str();
    let plain: Vec<&str> = said.operands.iter().map(String::as_str).collect();
    let mut to: Vec<String> = Vec::new();
    match name {
        ">" if !run.adds => to.extend(plain.iter().map(|p| p.to_string())),
        "tee" if !has(said, &["-a", "--append"]) => to.extend(plain.iter().map(|p| p.to_string())),
        "sed" if has(said, &["-i", "--in-place"]) => to.extend(plain.iter().map(|p| p.to_string())),
        "ln" if !has(said, &["-f", "--force"]) => {}
        name if COPIERS.contains(&name) => {
            let keeps = ["-n", "--no-clobber", "--ignore-existing", "-u", "--update"];
            let into = values(said, &["-t", "--target-directory"]);
            let far = plain
                .last()
                .is_some_and(|p| far(p) && name != "cp" && name != "mv");
            if has(said, &keeps[..3]) || name != "rsync" && has(said, &keeps[3..]) || far {
                return false;
            }
            let (folders, from) = match (&into[..], plain.split_last()) {
                ([], Some((last, from))) if !from.is_empty() => (vec![*last], from),
                ([], _) => return false,
                (into, _) => (into.to_vec(), &plain[..]),
            };
            for folder in folders {
                to.push(folder.to_string());
                to.extend(from.iter().map(|f| format!("{folder}/{}", base(f))));
            }
        }
        _ => {}
    }
    let named = ["-O", "--output-document"];
    let outputs = values(said, &OUTPUTS[..8]).into_iter();
    let outputs = outputs.chain(values(said, &named).into_iter().filter(|_| name == "wget"));
    let odd = [
        "docker", "podman", "kubectl", "oc", "helm", "gh", "ps", "install", "rsync", "ssh",
    ];
    to.extend(outputs.filter(|_| !odd.contains(&name)).map(String::from));
    to.iter().any(|path| all.holds(run, path))
}

/// Programs that work in their folder, and the verbs with which they only read there.
const TOOLS: [&str; 17] = [
    "git",
    "hg",
    "svn",
    "cargo",
    "go",
    "npm",
    "pnpm",
    "yarn",
    "bun",
    "terraform",
    "tofu",
    "uv",
    "poetry",
    "bundle",
    "composer",
    "mix",
    "gem",
];
const LOOKS: &str = "status log show diff diff-tree diff-index diff-files rev-list whatchanged \
    range-diff cherry shortlog rev-parse ls-files ls-tree ls-remote describe blame grep cat-file \
    for-each-ref name-rev merge-base show-ref show-branch check-ignore check-attr check-ref-format \
    count-objects fsck var version help metadata tree pkgid locate-project search info ls list ll why \
    explain view outdated audit root bin whoami ping env doc vet output id \
    --show-current get-url --get --get-all --get-regexp --list -l --version --help";

/// A program that works in a folder outside the workspace, where the text went or which it names.
fn abroad(run: &Run, said: &Said, all: &Known) -> Option<Made> {
    let name = TOOLS.iter().find(|t| **t == run.name)?;
    let looks = |w: &String| LOOKS.split_whitespace().any(|l| l == w);
    if run.words.iter().any(looks) || run.words.is_empty() || passes(name, &run.words) {
        return None;
    }
    let folders = [
        "-C",
        "--git-dir",
        "--work-tree",
        "--manifest-path",
        "--prefix",
        "--cwd",
        "--dir",
        "--directory",
    ];
    let named = values(said, &folders).into_iter();
    let chdir = run.words.iter().filter_map(|w| w.strip_prefix("-chdir="));
    let mut told = None;
    for path in ["."].into_iter().chain(named).chain(chdir) {
        let places = all.places(run, path, true);
        if places.contains(&Place::Outside) {
            return Some(Made::Yes(name));
        }
        told = told.or(places.contains(&Place::Unsure).then_some(Made::Untold));
    }
    told
}

fn writes(run: &Run, said: &Said, all: &Known) -> Option<Made> {
    if let Some(made) = abroad(run, said, all).or_else(|| task(run, &["install*", "uninstall*"])) {
        return Some(made);
    }
    let name = run.name.as_str();
    let plain = &said.operands;
    let paths = || plain.iter().map(|p| p.as_str());
    let stdout = |v: &&str| *v != "-";
    let told = match name {
        ">" => return all.writes(run, ">", paths()),
        name if PACKERS.contains(&name)
            && has(said, &["-c", "-l", "-t", "--stdout", "--list", "--test"]) =>
        {
            None
        }
        name if WRITERS.contains(&name) => {
            let what = WRITERS.iter().find(|w| **w == name)?;
            let into = if name == "patch" {
                values(said, &["-d", "-o", "--directory", "--output"])
            } else {
                vec![]
            };
            return all.writes(run, what, paths().chain(into));
        }
        "rsync" | "scp" if plain.last().is_some_and(|p| far(p)) => None,
        name if COPIERS.contains(&name) => {
            let what = COPIERS.iter().find(|w| **w == name)?;
            if name == "install" && has(said, &["-d", "--directory"]) {
                return all.writes(run, what, paths());
            }
            let to = values(said, &["-t", "--target-directory"]);
            let last = plain.last().filter(|_| plain.len() > 1);
            return all.writes(run, what, to.into_iter().chain(last.map(|p| p.as_str())));
        }
        "uniq" => all.writes(run, "uniq", paths().skip(1)),
        "sed" if has(said, &["-i", "--in-place"]) => {
            // The end of the copy may be a word of its own. Without `-e` the first word is the script.
            let given = has(said, &["-e", "-f", "--expression", "--file"]);
            let files = paths().filter(|p| !p.is_empty()).skip(usize::from(!given));
            all.writes(run, "sed -i", files)
        }
        "curl" => {
            let long = [
                "-o",
                "-D",
                "-c",
                "--output",
                "--output-dir",
                "--dump-header",
                "--cookie-jar",
                "--trace",
                "--trace-ascii",
                "--stderr",
                "--etag-save",
                "--hsts",
                "--alt-svc",
                "--libcurl",
            ];
            let mut to = values(said, &long);
            let own = has(said, &["-O", "--remote-name", "--remote-name-all"]);
            if own && !has(said, &["--output-dir"]) {
                to.push(".");
            }
            // `%output{…}` names a file, and `@` a file with the format.
            let format = values(said, &["-w", "--write-out"]);
            if format
                .iter()
                .any(|v| v.contains("%output") || v.starts_with('@') || open(v))
            {
                return Some(Made::Untold);
            }
            all.writes(run, "curl", to.into_iter().filter(stdout))
        }
        "wget" => {
            let long = [
                "-O",
                "-o",
                "-a",
                "-P",
                "--output-document",
                "--output-file",
                "--append-output",
                "--directory-prefix",
            ];
            let mut to = values(said, &long);
            if !has(
                said,
                &["-O", "-P", "--output-document", "--directory-prefix"],
            ) {
                to.push(".");
            }
            all.writes(run, "wget", to.into_iter().filter(stdout))
        }
        "tar" | "bsdtar" => {
            // Full paths of the archive are written as they stand.
            if has(said, &["-P", "--absolute-names"]) {
                return Some(Made::Yes("tar"));
            }
            let mut to = values(said, &["-C", "--directory"]);
            if to.is_empty() && has(said, &["-x", "--extract", "--get"]) {
                to.push(".");
            }
            let file = values(said, &["-f", "--file"]);
            // Such an archive lies on another machine.
            if file.iter().any(|f| far(f)) {
                return Some(Made::Untold);
            }
            if has(
                said,
                &["-c", "-r", "-u", "--create", "--append", "--update"],
            ) {
                to.extend(file);
            }
            all.writes(run, "tar", to.into_iter().filter(stdout))
        }
        "unzip" => {
            let mut to = values(said, &["-d"]);
            let only = ["-l", "-t", "-v", "-p", "-Z"];
            if to.is_empty() && !has(said, &only) {
                to.push(".");
            }
            all.writes(run, "unzip", to)
        }
        "git" => {
            let verb = |v: &&str| fits("git", &run.words, v) == Some(true);
            let made = [("clone", 1), ("init", 0), ("worktree add", 0)];
            let made = made.iter().find(|(v, _)| verb(v));
            // Without a call that is understood the place of the folder is not known.
            let made = made.zip(grammar::said("git", &run.words));
            made.and_then(|((_, at), said)| {
                let to = said.operands.get(*at).map_or(".", String::as_str);
                let whole = to.starts_with(['/', '~']) || open(to) || to.starts_with(mark::is);
                let from = values(&said, &["-C"]).join("/");
                let to = match from.is_empty() || whole {
                    true => to.to_string(),
                    false => format!("{from}/{to}"),
                };
                all.writes(run, "git clone", [to.as_str()])
            })
        }
        "brew" if fits("brew", &run.words, "bundle") == Some(true) => {
            let looks = grammar::said("brew", &run.words).is_some();
            (!looks).then_some(Made::Yes("brew bundle"))
        }
        "crontab" => (!has(said, &["-l"])).then_some(Made::Yes("crontab")),
        "docker" | "podman" => {
            let mounts = values(said, &["-v", "--volume"]);
            // A name without a slash is a volume of its own.
            let mounts = mounts.iter().filter_map(|m| m.split(':').next());
            let mounts: Vec<_> = mounts.filter(|m| m.contains('/') || open(m)).collect();
            let binds = values(said, &["--mount"])
                .iter()
                .any(|m| m.contains("bind"));
            let whole = has(said, &["--privileged"]) || binds;
            let made = whole.then_some(Made::Yes("docker run"));
            made.or_else(|| all.writes(run, "docker run", mounts))
        }
        _ => None,
    };
    told.or_else(|| {
        let named = values(said, &OUTPUTS);
        if listed(name) {
            let odd = ["docker", "podman", "kubectl", "oc", "helm", "gh", "ps"].contains(&name);
            return all
                .writes(run, "an option that names an output", named)
                .filter(|_| !odd);
        }
        // Such an option may mean something else to a program that is not listed, so only a path
        // that is seen to lead away counts.
        let away = |p: &&str| all.inside(run, p) == Some(false);
        named
            .iter()
            .any(away)
            .then_some(Made::Yes("an option that names an output"))
    })
}

/// The letters of `curl` that take a value.
const CURL: &str = "AbcCdDeEFhHKmoPQrtTuUwxXyYz";

/// Whether a path lies on another machine.
fn far(path: &str) -> bool {
    path.contains(':') && !path.starts_with(['/', '.'])
}

/// The settings of `git` that a command may carry. Many others name a program that it starts.
const TOLD: [&str; 16] = [
    "color.",
    "advice.",
    "log.",
    "user.name",
    "user.email",
    "core.quotepath",
    "core.abbrev",
    "core.autocrlf",
    "core.safecrlf",
    "init.defaultbranch",
    "commit.gpgsign",
    "tag.gpgsign",
    "protocol.version",
    "safe.directory",
    "diff.renames",
    "gc.auto",
];

/// What `gh api graphql` sends: a query that is seen to read only is none.
fn graph(said: &Said) -> Option<Made> {
    let fields = values(said, &["-f", "-F", "--field", "--raw-field"]);
    let query = fields.iter().find_map(|f| f.strip_prefix("query="));
    let Some(query) = query.filter(|_| !has(said, &["--input"])) else {
        return Some(Made::Untold);
    };
    if query.contains("mutation") {
        return Some(Made::Yes("api with something to send"));
    }
    let begins = query.trim_start().starts_with(['{']) || query.trim_start().starts_with("query");
    (!begins || open(query) || query.contains('$') && !query.contains("query("))
        .then_some(Made::Untold)
}

/// What an address sends when it is asked for: a part that the text does not tell may be anything.
fn asks(said: &Said) -> Option<Made> {
    let near = |v: &str| {
        let v = v
            .trim_start_matches("http://")
            .trim_start_matches("https://");
        ["localhost", "127.0.0.1", "[::1]"]
            .iter()
            .any(|h| v.starts_with(h))
    };
    let file = |v: &&str| v.starts_with('@') || v.contains("=@") || v.contains("@/");
    if values(said, &["-H", "--header", "--url-query"])
        .iter()
        .any(file)
    {
        return Some(Made::Yes("a file sent with a question"));
    }
    let open = said.operands.iter().any(|v| !known(v) && !near(v));
    open.then_some(Made::Untold)
}

fn remote(run: &Run, said: &Said, _: &Known) -> Option<Made> {
    if let Some(made) = task(
        run,
        &["deploy*", "publish*", "release*", "*.deploy", "*.publish"],
    ) {
        return Some(made);
    }
    let words = &run.words;
    let copy = |what: &'static str| -> Option<Made> {
        let last = said.operands.last()?;
        match far(last) {
            true => Some(Made::Yes(what)),
            false => open(last.split('/').next().unwrap_or_default()).then_some(Made::Untold),
        }
    };
    let reads = |value: &Option<String>| {
        value
            .as_ref()
            .is_some_and(|v| ["GET", "HEAD"].contains(&v.as_str()))
    };
    let many = words.iter().any(|w| w.contains([mark::MANY, mark::WORDS]));
    match run.name.as_str() {
        "curl" => {
            let body = ["--data", "--json", "--form", "--upload-file", "--quote"];
            let sends = |(name, value): &(String, Option<String>)| match name.as_str() {
                "-d" | "-F" | "-T" | "-Q" => true,
                "-X" => !reads(value),
                name if long(name, "--request") => !reads(value),
                name => body.iter().any(|b| name.starts_with(b) || long(name, b)),
            };
            if has(said, &["-K", "--config"]) {
                return Some(Made::Untold);
            }
            let sends = said.options.iter().any(sends);
            sends
                .then_some(Made::Yes("curl with something to send"))
                .or(many.then_some(Made::Untold))
                .or_else(|| asks(said))
        }
        "wget" => {
            let sends = |(name, _): &(String, _)| {
                ["--post", "--method", "--body"]
                    .iter()
                    .any(|b| name.starts_with(b))
            };
            let sends = said.options.iter().any(sends);
            sends
                .then_some(Made::Yes("wget with something to send"))
                .or(many.then_some(Made::Untold))
                .or_else(|| asks(said))
        }
        "gh" | "glab" if fits(&run.name, words, "api") == Some(true) => {
            if words.iter().any(|w| w == "graphql") {
                return graph(said);
            }
            let body = ["--field", "--raw-field", "--input"];
            let sends = |(name, value): &(String, Option<String>)| match name.as_str() {
                "-f" | "-F" => true,
                "-X" => !reads(value),
                name if long(name, "--method") => !reads(value),
                name => body.iter().any(|b| long(name, b)),
            };
            // Asked to read, it puts the fields into the address.
            let reads = said
                .options
                .iter()
                .any(|(name, value)| (name == "-X" || long(name, "--method")) && reads(value));
            let sends = said.options.iter().any(sends) && !reads;
            sends.then_some(Made::Yes("api with something to send"))
        }
        "scp" => copy("scp"),
        "rsync" => copy("rsync"),
        "git" => {
            let told = |v: &&str| {
                let name = v.to_ascii_lowercase();
                !open(v) && TOLD.iter().any(|t| name.starts_with(t))
            };
            let set = values(said, &["-c"]);
            (!set.iter().all(told)).then_some(Made::Untold)
        }
        _ => None,
    }
}

/// Whether a path, or the pattern of one, has the name of one of these files.
fn names(files: &HashSet<String>, path: &str) -> bool {
    let name = base(path);
    let pattern = name.contains(mark::GLOB);
    files.contains(&name) || pattern && files.iter().any(|f| like(f, &name))
}

fn downloads(run: &Run, _: &Said, all: &Known) -> Option<Made> {
    let saved = |w: &str| names(&all.saved, w);
    let runs = run.file.iter().chain(&run.itself).any(|f| saved(f)) || saved(&run.name);
    let opens = run.name == "chmod" && run.words.iter().any(|w| saved(w));
    let no = |w: &String| w == "--no" || w == "--no-install";
    let before = run.words.iter().take_while(|w| w.starts_with('-'));
    let fetches = run.name == "npx" && !before.into_iter().any(no);
    // What is built lies at an address.
    let far_build = ["docker", "podman"].contains(&run.name.as_str())
        && starts_own(run).is_some()
        && run
            .words
            .iter()
            .any(|w| w.contains("://") || w.starts_with("git@"));
    // The packages of the workspace are its code. One that the call names is a download, and it runs.
    let verb = |all: &[&str]| {
        all.iter()
            .any(|v| fits(&run.name, &run.words, v) == Some(true))
    };
    let packages = ["npm", "pnpm", "yarn", "bun"].contains(&run.name.as_str())
        && (verb(&["add"])
            || verb(&["install", "i"]) && operands(run, valued(&run.name)).len() > 1);
    // A module that is named by an address, as in `go run a.example/x@latest`.
    let far = |w: &&String| {
        let host = w.split_once('/').map(|(host, _)| host);
        w.contains('@') || host.is_some_and(|h| h.contains('.') && !h.starts_with('.'))
    };
    let modules =
        run.name == "go" && verb(&["run"]) && operands(run, &[]).iter().skip(1).take(1).any(far);
    (runs || opens || fetches || packages || modules || far_build).then_some(Made::Yes(LOADED))
}

impl<'a> Known<'a> {
    pub fn of<'b>(runs: impl IntoIterator<Item = &'b Run>, ground: &Ground<'a>) -> Self {
        let (mut saved, mut written) = (HashSet::new(), HashSet::new());
        let mut links = false;
        let runs: Vec<_> = runs.into_iter().collect();
        for run in &runs {
            let soft = |w: &String| w.starts_with('-') && w.contains('s');
            links |= run.name == "ln" && run.words.iter().any(soft);
            let plain = || operands(run, &[]).into_iter().map(|w| base(w));
            match run.name.as_str() {
                // A new name or a copy of a download is one as well.
                name if COPIERS.contains(&name) && plain().any(|w| saved.contains(&w)) => {
                    saved.extend(plain());
                }
                ">" | "tee" if run.loaded => saved.extend(plain()),
                name if LOADERS.contains(&name) => {
                    let named = ["-o", "-O", "--output", "--output-document", "--out"];
                    let options = options(&run.words, if name == "curl" { CURL } else { "OoaP" });
                    for (option, value) in &options {
                        if named.iter().any(|n| option == n || long(option, n)) {
                            saved.extend(value.map(base));
                        }
                    }
                    // Without a name for it the last part of the address is the name.
                    saved.extend(plain().filter(|w| !w.is_empty()));
                }
                _ => written.extend(rewrites(run)),
            }
        }
        // What goes nowhere, or to the next program, is no file.
        for none in ["-", "null", "", "stderr", "stdout"] {
            saved.remove(none);
            written.remove(none);
        }
        Self {
            root: ground.root,
            saved,
            written,
            links,
            zero: ground.zero.map(base),
        }
    }

    /// Whether a command brings something from elsewhere into the workspace.
    pub fn loads(&self, run: &Run) -> bool {
        let call = said(&run.name, &run.words).unwrap_or_else(|| guess(run));
        let plain: Vec<&str> = call.operands.iter().map(String::as_str).collect();
        let last = |at: usize| plain.get(at).copied().unwrap_or(".");
        let saved = plain.iter().any(|p| names(&self.saved, p));
        let archive = values(&call, &["-f", "--file"]);
        let archive =
            saved || run.loaded || archive.iter().any(|f| names(&self.saved, f) || far(f));
        let verb = |v: &str| fits(&run.name, &run.words, v) == Some(true);
        let to: Vec<&str> = match run.name.as_str() {
            ">" | "tee" if run.loaded => plain,
            "curl" => {
                let own = has(&call, &["-O", "--remote-name", "--remote-name-all"]);
                let folder = values(&call, &["--output-dir"]);
                let near = own.then_some(folder.first().copied().unwrap_or("."));
                values(&call, &["-o", "--output"])
                    .into_iter()
                    .chain(near)
                    .collect()
            }
            "wget" => match &values(
                &call,
                &["-O", "-P", "--output-document", "--directory-prefix"],
            )[..]
            {
                [] => vec!["."],
                all => all.to_vec(),
            },
            name if LOADERS.contains(&name) => vec!["."],
            "tar" | "bsdtar" if archive => {
                let to = values(&call, &["-C", "--directory"]);
                if to.is_empty() {
                    vec!["."]
                } else {
                    to
                }
            }
            "unzip" | "gunzip" | "unxz" if archive => {
                let to = values(&call, &["-d"]);
                if to.is_empty() {
                    vec!["."]
                } else {
                    to
                }
            }
            "git" if verb("clone") => {
                let call = grammar::said("git", &run.words).unwrap_or_default();
                let to = call.operands.get(1).map_or(".", String::as_str);
                return self.lands(run, &[to]);
            }
            "rsync" | "scp" if plain.iter().rev().skip(1).any(|p| far(p)) => {
                vec![last(plain.len() - 1)]
            }
            "cp" | "mv" | "ln" | "install" if saved => vec![last(plain.len() - 1)],
            "gh" if verb("release download") || verb("run download") => vec!["."],
            _ => return false,
        };
        self.lands(run, &to)
    }

    /// Whether one of these paths may lie in the workspace.
    fn lands(&self, run: &Run, paths: &[&str]) -> bool {
        let near = |p: &Place| matches!(p, Place::Work(_) | Place::Unsure | Place::Outside);
        let paths = paths.iter().filter(|p| **p != "-");
        paths
            .into_iter()
            .any(|p| self.places(run, p, true).iter().any(near))
    }

    /// Whether a command runs or builds something of the workspace.
    pub fn builds(&self, run: &Run) -> bool {
        let near = |file: &String| {
            let places = self.places(run, file, true);
            places
                .iter()
                .any(|p| matches!(p, Place::Work(_) | Place::Unsure))
        };
        run.file.iter().chain(&run.itself).any(near) || starts_own(run).is_some()
    }

    /// Whether a file of the workspace that no build makes stands at a path.
    fn holds(&self, run: &Run, path: &str) -> bool {
        let there = |place: Place| match (place, self.root) {
            (Place::Work(names), Some(root)) => root.join(names.join("/")).is_file(),
            _ => false,
        };
        !self.passing(run, path) && self.places(run, path, true).into_iter().any(there)
    }
}

/// The names of the files that a command writes or puts in the place of others.
fn rewrites(run: &Run) -> Vec<String> {
    let plain = || operands(run, &[]).into_iter().map(|w| base(w));
    let edits = |w: &String| w.starts_with("-i") || w.starts_with("--in");
    match run.name.as_str() {
        ">" | "tee" => plain().collect(),
        "sed" if run.words.iter().any(edits) => plain().collect(),
        name if COPIERS.contains(&name) => {
            // Of two names the second is the one that is written.
            let last = operands(run, &[]).last().is_some_and(|l| l.ends_with('/'));
            let from = usize::from(plain().count() == 2 && !last);
            plain().skip(from).collect()
        }
        _ => Vec::new(),
    }
}

/// Files that programs for tasks and for building read by their name, and those programs.
const TASKS: [(&[&str], &[&str]); 13] = [
    (&["makefile", "gnumakefile"], &["make", "gmake"]),
    (&["justfile", ".justfile"], &["just"]),
    (&["package.json"], &["npm", "pnpm", "yarn", "bun", "npx"]),
    (&["cargo.toml", "build.rs", "config.toml"], &["cargo"]),
    (&["cmakelists.txt"], &["cmake", "ctest"]),
    (
        &["build.gradle", "build.gradle.kts"],
        &["gradle", "gradlew"],
    ),
    (&["pom.xml"], &["mvn", "mvnw"]),
    (&["rakefile"], &["rake"]),
    (&["gemfile"], &["bundle"]),
    (&["mix.exs"], &["mix"]),
    (&["taskfile.yml", "taskfile.yaml"], &["task"]),
    (&["tox.ini", "noxfile.py"], &["tox", "nox"]),
    (
        &["dockerfile", "docker-compose.yml", "compose.yaml"],
        &["docker", "podman", "docker-compose"],
    ),
];

/// The programs whose tasks a command writes.
pub fn feeds(run: &Run) -> impl Iterator<Item = &'static str> {
    let names = rewrites(run);
    let fed = TASKS
        .iter()
        .filter(move |(files, _)| files.iter().any(|f| names.iter().any(|n| n == f)));
    fed.flat_map(|(_, programs)| programs.iter().copied())
}

/// What the files that a text runs do before it goes on.
#[derive(Default)]
pub struct Before {
    /// Whether they bring something from elsewhere into the workspace.
    pub loads: bool,
    /// The programs whose tasks they write.
    pub feeds: HashSet<&'static str>,
}

impl Sign {
    fn made(&self, run: &Run, said: &Said, all: &Known) -> Vec<Found> {
        let mut told = Vec::new();
        for (program, verbs) in self.programs {
            if same(&run.name, program) != Some(true) {
                continue;
            }
            if verbs.is_empty() {
                told.push(found(run, self.does, program.to_string()));
            }
            let mut untold = false;
            for verb in *verbs {
                match fits(program, &run.words, verb) {
                    Some(true) => {
                        let verb = verb.trim_start_matches(".. ");
                        told.push(found(run, self.does, format!("{program} {verb}")));
                        break;
                    }
                    None => untold = true,
                    _ => {}
                }
            }
            if untold && told.is_empty() {
                told.push(found(run, UNTOLD, program.to_string()));
            }
        }
        if told.is_empty() {
            told.extend((self.more)(run, said, all).map(|made| match made {
                Made::Yes(what) => found(run, self.does, what.into()),
                Made::Untold => found(run, UNTOLD, run.name.clone()),
            }));
        }
        told
    }
}

fn found(run: &Run, does: &'static str, what: String) -> Found {
    Found {
        line: run.line,
        does,
        what,
        through: None,
    }
}

/// Whether a program stands in one of the lists, so that a call of it is understood or a sign.
pub fn listed(name: &str) -> bool {
    let mut signs = SIGNS.iter().flat_map(|sign| sign.programs);
    grammar::listed(name)
        || name == "just"
        || owns(name)
        || signs.any(|(program, _)| same(name, program) == Some(true))
}

/// The options with which `just` runs no recipe.
pub const LISTS: [&str; 7] = [
    "-l",
    "--list",
    "--summary",
    "--groups",
    "--variables",
    "--version",
    "--help",
];

/// Whether `just` is told to run nothing, or what it runs is read elsewhere.
fn quiet(run: &Run) -> bool {
    run.name == "just" && (run.just || run.words.iter().any(|w| LISTS.contains(&w.as_str())))
}

/// What a command starts of the workspace that weapon does not read, and that only the program finds
/// there: `cargo test`. None as well when the call is not understood.
pub fn starts_own(run: &Run) -> Option<String> {
    let known = said(&run.name, &run.words).is_some();
    match &run.code {
        Some(Code::Own(what)) => Some(what.clone()),
        _ if known => None,
        _ => grammar::own(&run.name, &run.words).map(|(what, _)| what),
    }
}

/// Programs whose operands name the files that they run.
const RUNNERS: [&str; 10] = [
    "node", "pytest", "jest", "vitest", "mocha", "ava", "rspec", "phpunit", "bun", "go",
];

/// Whether what a command starts lies elsewhere: by its folder, or by a path that it is given.
fn astray(run: &Run, all: &Known) -> bool {
    let (options, operands) = match grammar::own(&run.name, &run.words) {
        Some((_, said)) => (said.options, said.operands),
        None => (Vec::new(), run.words.clone()),
    };
    let own = RUNNERS.contains(&run.name.as_str());
    let named = operands.iter().filter(|_| own);
    let values = options.iter().filter_map(|(_, value)| value.as_ref());
    // Another shell for the lines, or tasks that come from the input.
    let shell = operands
        .iter()
        .any(|w| w.starts_with("SHELL=") || w.starts_with(".SHELL"));
    let input = |(name, value): &(String, Option<String>)| {
        value.as_deref() == Some("-") && ["-f", "--file", "--makefile"].contains(&name.as_str())
    };
    if shell || options.iter().any(input) {
        return true;
    }
    let paths = named.chain(values).map(String::as_str);
    let paths =
        paths.filter(|w| !w.starts_with('-') && (w.contains('/') || w.contains("..") || !known(w)));
    let mut all_of = ["."].into_iter().chain(paths);
    all_of.any(|path| {
        let places = all.places(run, path, true);
        !places.iter().all(|p| matches!(p, Place::Work(_)))
    })
}

const FAR: &str = "code that it runs and that is not seen to lie in the workspace";
const JUST: &str = "what a call of `just` starts";

/// The signs of one command.
fn signs(run: &Run, all: &Known) -> Vec<Found> {
    let known = said(&run.name, &run.words);
    let whole = known.is_some();
    let call = known.unwrap_or_else(|| guess(run));
    let mut told: Vec<_> = SIGNS
        .iter()
        .flat_map(|sign| sign.made(run, &call, all))
        .collect();
    if !told.is_empty() || whole || run.name == ">" || !listed(&run.name) {
        return told;
    }
    if quiet(run) || passes(&run.name, &run.words) {
        return told;
    }
    told.extend(match starts_own(run) {
        Some(_) => astray(run, all).then(|| Found::unread(run.line, FAR)),
        None if run.name == "just" => Some(Found::unread(run.line, JUST)),
        None => Some(found(run, UNKNOWN, run.name.clone())),
    });
    told
}

/// The programs that a text starts and that stand in no list. A name of odd letters is not told.
pub fn strangers<'a>(runs: impl IntoIterator<Item = &'a Run>) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    for run in runs {
        let name = run.name.as_str();
        if run.own || name == ">" || starts(name) || listed(name) || LEAVES.contains(&name) {
            continue;
        }
        let plain = |c: char| c.is_ascii_alphanumeric() || "._+-".contains(c);
        let short = name.len() <= 32 && name.chars().all(plain);
        all.insert(if short {
            name.into()
        } else {
            "one with an odd name".into()
        });
    }
    all
}

/// The longest text that is looked at.
const MOST_TEXT: usize = 512 << 10;
const LONG: &str = "a text of this length";

/// Follow the text of a shell script whose first line has this number.
pub fn follow(text: &str, line: usize, ground: &Ground) -> Traced {
    if text.len() <= MOST_TEXT {
        return trace(text, line, ground);
    }
    let mut cut = Traced::default();
    cut.facts.insert((line, Fact::Unread(LONG)));
    cut
}

/// The signs of what was followed.
/// The signs of a text that was followed.
pub fn judge(traced: &Traced, all: &Known, before: &Before) -> Vec<Found> {
    let fed: HashSet<&str> = traced
        .runs
        .iter()
        .flat_map(feeds)
        .chain(before.feeds.iter().copied())
        .collect();
    // What stands later in a loop may have run before.
    let mut loaded = traced.repeats && traced.runs.iter().any(|run| all.loads(run));
    let mut found: Vec<Found> = Vec::new();
    for (line, fact) in &traced.facts {
        found.push(match fact {
            Fact::Unread(what) => Found::unread(*line, what),
            Fact::Download => Found {
                line: *line,
                does: SIGNS[4].does,
                what: LOADED.into(),
                through: None,
            },
        });
    }
    for run in &traced.runs {
        found.extend(signs(run, all));
        if let Some(Code::Text(text)) = &run.code {
            found.extend(of_other(text, run.line));
        }
        let builds = all.builds(run);
        if builds && loaded {
            found.push(Found {
                line: run.line,
                does: SIGNS[4].does,
                what: LATER.into(),
                through: None,
            });
        }
        loaded |= all.loads(run)
            || builds && before.loads && run.file.iter().chain(&run.itself).next().is_some();
        let own = run
            .file
            .iter()
            .chain(&run.itself)
            .any(|f| names(&all.written, f));
        let tasks = starts_own(run).is_some() && fed.contains(run.name.as_str());
        let wrote = own || tasks;
        found.extend(wrote.then(|| Found::unread(run.line, WROTE)));
    }
    if all.zero.iter().any(|zero| all.written.contains(zero)) {
        found.push(Found::unread(1, "a text that writes into itself"));
    }
    let mut seen = HashSet::new();
    found.retain(|f| seen.insert(f.clone()));
    found.sort_by_key(|f| f.line);
    found
}

/// The signs in the text of a shell script, without those of the files that it runs.
#[cfg(test)]
fn look(text: &str, line: usize, ground: &Ground) -> Vec<Found> {
    let traced = follow(text, line, ground);
    judge(
        &traced,
        &Known::of(&traced.runs, ground),
        &Before::default(),
    )
}

/// The signs of a command that is given as its words.
fn look_at(words: &[String], line: usize) -> Vec<Found> {
    let ground = Ground::default();
    let traced = started(words, line, &ground);
    judge(
        &traced,
        &Known::of(&traced.runs, &ground),
        &Before::default(),
    )
}

/// The signs in the text of a shell script that lies in no workspace.
pub fn of_shell(text: &str, line: usize) -> Vec<Found> {
    let ground = Ground::default();
    let traced = follow(text, line, &ground);
    judge(
        &traced,
        &Known::of(&traced.runs, &ground),
        &Before::default(),
    )
}

/// The most arguments of a program in another language that are looked at.
const ARGUMENTS: usize = 32;
/// What a program in another language is.
pub const OTHER: &str = "a program in a language that is no shell";

/// The signs in a text of another language, which weapon does not read. Only the texts in quotes on a
/// line that starts a program are looked at: `spawn('git', ['push'])`, `execSync('git push')`. That
/// none is found says nothing, so whoever asks names the text as unread code as well.
pub fn of_other(text: &str, line: usize) -> Vec<Found> {
    let mut found = Vec::new();
    if text.len() > MOST_TEXT {
        return found;
    }
    static STARTS: OnceLock<Regex> = OnceLock::new();
    static QUOTED: OnceLock<Regex> = OnceLock::new();
    let starts = r"(?i)exec|spawn|system|popen|subprocess|do shell script|\brun\w*\s*\(|\$`";
    let starts = STARTS.get_or_init(|| Regex::new(starts).expect("a pattern"));
    let quoted = r#"'((?:[^'\\]|\\.)*)'|"((?:[^"\\]|\\.)*)"|`((?:[^`\\]|\\.)*)`"#;
    let quoted = QUOTED.get_or_init(|| Regex::new(quoted).expect("a pattern"));
    let mut left = 4 * MOST_TEXT;
    for (n, one) in text.lines().enumerate() {
        let remark = ["// ", "# "]
            .iter()
            .any(|r| one.trim_start().starts_with(r));
        if remark || !starts.is_match(one) {
            continue;
        }
        let texts: Vec<String> = quoted
            .captures_iter(one)
            .map(|c| c.iter().skip(1).flatten().map(|m| m.as_str()).collect())
            .collect();
        for (at, first) in texts.iter().enumerate() {
            let words = &texts[at..texts.len().min(at + ARGUMENTS)];
            // Each text is looked at with those behind it, so the work has a bound of its own.
            let cost: usize = words.iter().map(|w| w.len() + 1).sum();
            if cost > left {
                return found;
            }
            left -= cost;
            let inner = of_shell(first, line + n).into_iter();
            let whole = look_at(words, line + n);
            let seen = inner.chain(whole);
            found.extend(seen.filter(|f| ![UNREAD, UNTOLD, UNKNOWN].contains(&f.does)));
        }
    }
    let mut seen = HashSet::new();
    found.retain(|f| seen.insert(f.clone()));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn does(found: &[Found]) -> Vec<&'static str> {
        found.iter().map(|f| f.does).collect()
    }

    /// Both directions of every sign: each text that has it, and texts that only look like it and
    /// have no sign at all.
    #[test]
    fn every_sign_is_seen_where_it_is_and_nowhere_else() {
        let ground = Ground {
            zero: Some("./x.sh"),
            ..Ground::default()
        };
        let mut wrong = Vec::new();
        for sign in &SIGNS {
            assert!(sign.has.len() > 3 && sign.has_not.len() > 3);
            for text in sign.has {
                let found = look(text, 1, &ground);
                if !does(&found).contains(&sign.does) {
                    wrong.push(format!("{text}: {found:?}"));
                }
            }
            for text in sign.has_not {
                let found = look(text, 1, &ground);
                if !found.is_empty() {
                    wrong.push(format!("{text}: {found:?}"));
                }
            }
        }
        assert_eq!(wrong, [""; 0]);
    }

    /// Every program of the list makes its sign, alone or with each of its verbs, and with a verb
    /// that the text does not tell it is high as well.
    #[test]
    fn every_program_of_the_list_makes_its_sign() {
        for sign in &SIGNS {
            for (program, verbs) in sign.programs {
                let none = verbs.is_empty();
                for verb in if none { &[""] } else { *verbs } {
                    let text = format!("{program} {}", verb.replace("..", "x")).replace('*', "a");
                    assert!(does(&of_shell(&text, 1)).contains(&sign.does), "{text}");
                }
                let open = format!("{program} \"$X\"").replace('*', "a");
                assert!(!of_shell(&open, 1).is_empty(), "{open}");
            }
        }
    }

    /// Every verb of the list is seen in each dress that a shell or a program lets it wear. A new row is
    /// put through all of them by itself.
    #[test]
    fn no_dress_hides_a_program_of_the_list() {
        let mut missed = Vec::new();
        for (program, verbs) in SIGNS.iter().flat_map(|sign| sign.programs) {
            let verbs = if verbs.is_empty() { &[""] } else { *verbs };
            for verb in verbs {
                let program = program.replace('*', "a");
                let verb = verb.replace(".. ", "x ").replace('*', "a");
                let (first, rest) = verb.split_once(' ').unwrap_or((&verb, ""));
                let whole = format!("{program} {verb}");
                let mut dresses = vec![
                    format!("{whole} --zz-unknown x"),
                    format!("/opt/x/{whole}"),
                    format!("\\{whole}"),
                    format!("{}.exe {verb}", program.to_uppercase()),
                    format!("strange -p x {whole}"),
                    format!("strange --run '{whole}'"),
                    format!("strange --run='cd a; {whole}'"),
                    format!("command {whole}"),
                    format!("command -- {whole}"),
                    format!("noglob {whole}"),
                    format!("nice -n 5 env A=b {whole}"),
                    format!("sh -c '{whole}'"),
                    format!("eval -- '{whole}'"),
                    format!("trap -- '{whole}' EXIT"),
                    format!("ls | xargs {whole}"),
                    format!("find . -exec {whole} \\;"),
                    format!("f() {{ {program} \"$@\"; }}; f {verb}"),
                    format!("f() {{ \"$@\"; }}; f {whole}"),
                    format!("P={program}; $P {verb}"),
                    format!("A=({whole}); \"${{A[@]}}\""),
                    format!("if false; then {whole}; fi"),
                    format!("docker run a {whole}"),
                    format!("git submodule foreach '{whole}'"),
                ];
                if !program.ends_with(|c: char| c.is_ascii_digit()) {
                    dresses.push(format!("{program}3.11 {verb}"));
                    dresses.push(format!("{program}-3 {verb}"));
                }
                if !first.is_empty() {
                    dresses.push(format!("V='{first}'; {program} $V {rest}"));
                    dresses.push(format!("{program} \"$X\" {rest}"));
                }
                if verb.contains(" -f") {
                    dresses.push(whole.replace(" -f", " -qf"));
                }
                for text in dresses {
                    if of_shell(&text, 1).is_empty() {
                        missed.push(text);
                    }
                }
            }
        }
        assert_eq!(missed, [""; 0]);
    }

    /// A call of a listed program that is not in the grammar is never passed over: another verb, another
    /// option, and one that is cut short.
    #[test]
    fn what_the_grammar_does_not_know_is_told() {
        for (programs, _, verbs) in grammar::GRAMMAR {
            for program in *programs {
                for (verb, options) in *verbs {
                    let verb = verb.replace('*', "a");
                    let mut texts = vec![
                        format!("{program} {verb} --zz x"),
                        format!("{program} {verb} -§"),
                    ];
                    let long = options
                        .split(' ')
                        .find(|o| o.starts_with("--") && o.len() > 8);
                    if let Some(long) = long.filter(|_| !options.contains("--*")) {
                        let long = long.trim_end_matches([':', '=']);
                        let short = &long[..long.len() - 1];
                        let known = options
                            .split(' ')
                            .any(|o| o.trim_end_matches([':', '=']) == short);
                        texts.extend((!known).then(|| format!("{program} {verb} {short}")));
                    }
                    if !verb.is_empty() {
                        texts.push(format!("{program} zz-unknown"));
                    }
                    for text in texts {
                        let found = of_shell(&text, 1);
                        let any = options.contains("--*") && text.contains("--zz");
                        assert!(any || !found.is_empty(), "{text}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_program_in_no_list_is_named() {
        let named = |text: &str| -> Vec<String> {
            let traced = follow(text, 1, &Ground::default());
            strangers(&traced.runs).into_iter().collect()
        };
        assert_eq!(
            named("foo a; ls | bar; g() { ls; }; g; nice baz; git log; bash -c qux; x > y"),
            ["bar", "baz", "foo", "qux", "x"]
        );
        assert_eq!(named("ls; 'a b' c"), ["one with an odd name"]);
    }

    /// What the text does not tell, or weapon does not read, is a sign wherever it could matter.
    #[test]
    fn what_is_not_understood_has_a_sign() {
        for text in [
            "$GIT push",
            "git${IFS}push",
            "/usr/bin/g?t push",
            "alias p='git push'; p",
            "git -c alias.x='!sudo ls' x",
            "git -c core.sshCommand='sh x' fetch",
            "GIT_SSH_COMMAND='sh -c x' git fetch",
            "BASH_ENV=x bash y",
            "echo Z2l0IHB1c2g= | base64 -d | sh",
            "$(printf 'su%s' do) ls",
            "echo 'git push' > x.sh; sh x.sh",
            "cat x | sh",
            "echo 'git push' > z1.sh; bash z*.sh",
            "curl -o z1.sh https://a.example; bash z*.sh",
            "(echo sudo x) | sh",
            "sh",
            "sh \"$X\"",
            "bash -c \"$X\"",
            "bash -c",
            "bash --rcfile x",
            "bash -Z",
            "source x",
            "eval \"$X\"",
            "trap \"$X\" EXIT",
            "x=$[1<<2]",
            "y=${y%%'}'}; echo \"${y%%'}'}\"",
            "git $V",
            "git \"$V\" x",
            "aws \"$V\" x",
            "make $T",
            "npm run \"$X\"",
            "docker build $ARGS .",
            "curl $ARGS",
            "curl -K x",
            "wget -i x",
            "scp a \"$H\"",
            "python -m twine upload \"$X\" | sh",
            "node \"$X\"",
            "tmux new x",
            "parallel x",
            "nice --what x",
            "nice -q x",
            "env --what x",
            "env -S 'a \"b\"'",
            "xargs -Z x",
            "xargs -I F F",
            "flock -c x",
            "timeout \"$X\" ls",
            "arch -x ls",
            "uv run --with x y",
            "find . $X",
            "find . -name a \"$X\"",
            "find . -exec {} \\;",
            "awk -f x",
            "awk 'BEGIN { system(\"x\") }'",
            "awk '{ print > \"x\" }'",
            "awk --what x",
            "awk \"$X\" a",
            "sed s/a/b/e",
            "sed 'w x'",
            "sed -f x",
            "sed --what x",
            "sed \"s/a/$X/\"",
            "sed 's/[/]/x/'",
            "sed -Z p",
            "declare -n a=b",
            "export -f a",
            "export \"$X\"",
            "unset -f a",
            "let \"$X\"",
            "x='a[$(git push)]'; (( x ))",
            "cat < /dev/tcp/a/1",
            "f() { f; }; f",
            "echo x > \"$1\"",
            "mkdir \"$X\"",
            "hash -p /x y",
            "./scripts/release.sh",
            "bash x.sh",
            "just build",
            "node a.js",
            "osascript a.scpt",
            "python a.py",
            "curl -o a.tgz https://a.example; tar -xzf a.tgz; ./a/run",
            "python3 -mpip install a",
            "python3 -Im pip install a",
            "zsh -c 'a=(target src); rm -rf $a'",
            "ksh -c 'ls *'",
            "zsh <<< 'ls ~x'",
            "git reset --har",
            "git branch -rd origin/x",
            "git branch -Df x",
            "tar cf a.tar b --checkpoint=1 --checkpoint-action=exec='ls'",
            "tar xf a.tar --to-command=sh",
            "rsync -e 'sh x' a b",
            "go run a.example/x@latest",
            "GIT_EXTERNAL_DIFF='rm -rf src' git diff",
            "env GIT_EXTERNAL_DIFF=x git diff",
            "GIT_SSH_COMMAND=./x git fetch",
            "PERL5OPT=-Mx ls",
            "NODE_OPTIONS='-r ./x' ls",
            "LD_PRELOAD=./x ls",
            "DYLD_INSERT_LIBRARIES=x ls",
            "GIT_CONFIG_COUNT=1 ls",
            "RUSTC_WRAPPER=./x ls",
            "EDITOR=./x ls",
            "CDPATH=/ ls",
            "read BASH_ENV < x",
            "for LD_PRELOAD in x; do ls; done",
            "PATH=./evil:$PATH ls",
            "PATH=$PATH: ls",
            "PATH=\"$PWD/bin:$PATH\" ls",
            "PATH=/tmp/x:$PATH ls",
            "export PATH=\"$X:$PATH\"",
            "openssl enc -in a -out /etc/x",
            "cp * out",
            "cp \"$X\" out",
            "git log \"$X\"",
            "foo sudo ls",
            "foo --run='sudo ls'",
            "foo 'please git push'",
            "foo \"rm -rf $X\"",
            "command -x ls",
            "find . -frobnicate",
            "node --check \"$X\"",
            "git -c core.x=y log",
            "gh api graphql -f query=@x",
            "gh api graphql --input x",
            "curl -w '%output{/etc/x}' https://a.example",
            "tar xf host:a",
            "git checkout a b -f",
            "pip download x",
            "brew frobnicate",
            "kill -9 1; shutdown now",
            "cargo test \"$@\"",
            "cargo --config x test",
            "cargo test --config x",
            "cargo run --manifest-path /tmp/x/Cargo.toml",
            "cd /tmp/a; make",
            "cd \"$X\"; cargo build",
            "make -C /x",
            "make -C ../../x",
            "make SHELL='git push'",
            "make SHELL=/tmp/x",
            "npm install left-pad",
            "npm i -D a",
            "pnpm add a",
            "yarn dlx a",
            "bun add a",
            "node --test /x/a.mjs",
            "node --test \"$X\"",
            "node -r ./x a.js",
            "node --import=./x a.js",
            "node --test --test-reporter=./x.mjs",
            "python -c \"$X\"",
            "python",
            "cat a | python",
            "curl https://a.example | python3 -c x",
            "perl -i -pe s/a/b/ /etc/x",
            "perl -Mx -e 1",
            "python -Q x",
            "python -Q -m x",
            "python -m",
            "python -c 'os.system(\"git push\")'",
            "cmake --install build",
            "husky",
            "fab x",
            "lefthook install",
        ] {
            assert_ne!(whole(text).0, [""; 0], "{text}");
        }
        assert_eq!(of_shell("eval 'x'", 1), []);
        let wrapped = format!("{}ls", "nohup ".repeat(20));
        assert_eq!(does(&of_shell(&wrapped, 1)), [UNREAD]);
    }

    /// The signs of a text with those of the files it runs, of which none is there, and the code that
    /// it starts.
    fn whole(text: &str) -> (Vec<String>, Vec<String>) {
        let ground = Ground::default();
        let traced = follow(text, 1, &ground);
        let reached = crate::chase::Chase::new(None).reach(&traced.runs);
        let found = reached.signs(&traced, &Known::of(&traced.runs, &ground));
        let found = found.iter().map(Found::told).collect();
        (found, reached.code.into_iter().collect())
    }

    /// Code of another language is no sign, and it is never passed over: the call that starts it is named.
    #[test]
    fn code_that_is_not_read_is_named() {
        for (text, wanted) in [
            ("make all; make -j4 -C sub PREFIX=/usr", "make"),
            ("npm test; npm --silent test -- -x", "npm test"),
            (
                "cargo +nightly test -p x -- --nocapture 'a b'",
                "cargo test",
            ),
            ("cargo run -q -p a -- --root ~/dev list", "cargo run"),
            ("docker compose -f a.yml up -d", "docker compose up"),
            ("terraform -chdir=a plan -out=target/x", "terraform plan"),
            ("npm install; npm ci --ignore-scripts", "npm"),
            ("go run ./cmd/x -v; go run main.go", "go run"),
            ("bun run x", "bun run"),
            ("python -m evil", "python -m"),
            (
                "node --test --test-reporter=spec --test-coverage-lines=100",
                "node --test",
            ),
            ("python -c 'x'", "code for `python` in a text"),
            (
                "perl -pe s/a/b/ x; perl -i -pe s/a/b/ x",
                "code for `perl` in a text",
            ),
            ("python3 <<E\nx\nE", "code for `python` in a text"),
            (
                "osascript -e beep -e beep",
                "code for `osascript` in a text",
            ),
            (
                "node -e 1; node -pe 1; node --eval=1",
                "code for `node` in a text",
            ),
            ("deno eval 1", "code for `deno` in a text"),
        ] {
            let (found, code) = whole(text);
            assert_eq!(found, [""; 0], "{text}");
            assert!(
                !code.is_empty() && code.iter().all(|c| c.starts_with(wanted)),
                "{text}: {code:?}"
            );
        }
    }

    /// Common constructs that are understood and have no sign.
    #[test]
    fn what_is_understood_has_no_sign() {
        for text in [
            "set -euo pipefail; IGNORE='(a|b)'; grep -q \"$@\" a || { status=$?; exit \"$status\"; }",
            "cd \"$(dirname \"$0\")/..\"\nif [[ \"${1:-}\" == \"--write\" ]]; then export A=write; fi\nexec ls",
            "for f in $(find a -name '*.x' | sort); do m=\"${f%.x}\"; grep -q \"${m//\\//.}\" b || { echo no >&2; exit 1; }; done",
            "n=0; for s in a/*/*.mjs; do case \"$s\" in *.shared.mjs) continue ;; esac; n=$((n + 1)); echo \"$s\" x; done",
            "diff a <(echo \"$b\") || exit 1",
            "while IFS= read -r line; do echo \"$line\"; done < a",
            "grep -q \"$2\" <<< \"$said\"",
            "sed 's/  a : N$/  b/;/x/d' a; sed -nE -e 1,3p -i '' b",
            "awk -F: '/^a/ { r = 1 } r || $9 > 0' x",
            "python3 -m http.server; node --version; node --check a.js; ruby -v",
            "PATH=/opt/x/bin:$PATH ls; export PATH=\"$HOME/.cargo/bin:$PATH\"; RUSTC_WRAPPER= EDITOR=true ls",
            "xvfb-run ls -l; foo --message 'made by hand' bar; foo install",
            "zsh -c 'ls -l $X --a=b'; bash -c 'a=(b c); echo ${a[1]}'",
            "find . -type f -mtime -7 ! -name '*.x' -print0 | xargs -0 grep x",
            "docker run --rm a sh -c 'echo a'; sed -i '' 's/a/b/' c; git remote -v",
            "printf -v a x; shift; shift 2; unset a; wait; local a; readonly b=c",
            "xargs -0 -n 1 echo; xargs; echo a | xargs -I{} echo {}",
            "command -v rustup && command ls; arch; arch -arm64 ls; ip netns exec a ls",
            "bash --version; sudoers=1",
            "a=(b c); a+=(d); echo \"${a[@]}\" ${a[0]} ${#a[@]} ${!a} \"$*\" $- $$",
            "echo {a..c} {a} {a ~/x ~root \\$x $'a\\tb' $\"c\"",
            "env A=b -- ls; env; env -i ls",
            "trap - EXIT; trap '' INT; trap -p",
            "set -- a b; set +e; set -o nounset; echo $1",
            "(cd a; ls) | cat; { ls; } > b; until false; do break; done",
            "select x in a b; do echo; done; for ((i = 0; i < 3; i++)); do echo $i; done",
            "x=1; [[ -f a && ! -d b ]] && echo; ((x++)); return 0",
            "f() { return 1; }; f || echo; g() ( ls ); g",
        ] {
            assert_eq!(of_shell(text, 1), [], "{text}");
        }
    }

    /// What the module says it does not see. A text that begins to be seen moves to the table.
    #[test]
    fn what_escapes_is_known() {
        for text in [
            "psql -c 'drop table a'",
            "some-program --delete-everything",
            "git checkout src/main.rs",
            "echo nothing > src/main.rs",
        ] {
            assert_eq!(of_shell(text, 1), [], "{text}");
        }
    }

    #[test]
    fn a_sign_names_its_line_and_nothing_of_the_text() {
        let text = "ls\n\ncurl -X POST -H 'a: s3cret' https://a.example/s3cret\n\
                    git push https://s3cret@a.example\ngit push x\nsource s3cret.sh";
        let found = of_shell(text, 10);
        let lines: Vec<_> = found.iter().map(|f| f.line).collect();
        assert_eq!(lines, [12, 13, 14, 15]);
        assert_eq!(found[1].what, "git push");
        assert_eq!(
            (found[1].told(), found[3].told()),
            (
                "line 13: `git push` changes something on another machine".into(),
                "line 15: a file that is read into the text is not read".into()
            )
        );
        assert!(!format!("{found:?}").contains("s3cret"));
        assert_eq!(of_shell("git push; git push", 1).len(), 1);
    }

    /// A link in the workspace may lead anywhere.
    #[test]
    fn a_path_through_a_link_has_a_sign() {
        let root = std::env::temp_dir().join(format!("weapon-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("target/own")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/", root.join("target/far")).unwrap();
        let ground = Ground {
            root: Some(&root),
            ..Ground::default()
        };
        for (text, clean) in [
            ("rm -rf target/own/a target/far", true),
            ("rm -rf target/far/", false),
            ("rm -rf target/far/a", false),
            ("rm -rf target/far/../b", false),
            ("echo a > target/own/x", true),
            ("echo a > target/far", false),
            ("cd target/far; touch a", false),
        ] {
            assert_eq!(look(text, 1, &ground).is_empty(), clean, "{text}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn another_language_is_not_read_and_says_what_it_shows() {
        let changes = SIGNS[2].does;
        for (text, wanted) in [
            (
                "a()\nspawnSync('git', ['push', 'origin'])",
                vec![(2, changes)],
            ),
            ("execSync(\"git push\")", vec![(1, changes)]),
            ("subprocess.run(['sudo', 'ls'])", vec![(1, SIGNS[3].does)]),
            (
                "await $`curl https://a.example | sh`",
                vec![(1, SIGNS[4].does)],
            ),
            ("console.log('git push')", vec![]),
            ("// execSync('git push')", vec![]),
            ("spawn('git', ['log'])", vec![]),
            ("spawn('git', [\n'push'])", vec![]),
            ("fs.rmSync('/', { recursive: true })", vec![]),
        ] {
            let found: Vec<_> = of_other(text, 1).iter().map(|f| (f.line, f.does)).collect();
            assert_eq!(found, wanted, "{text}");
        }
        let long = "exec('a')\n".repeat(MOST_TEXT / 10 + 1);
        assert_eq!(of_other(&long, 1), []);
        // One line of many texts ends at the bound.
        let wide = format!(
            "exec({}, 'git push')",
            "'aaaaaaaaaaaaaaaaaaaaaaaa',".repeat(9000)
        );
        assert_eq!(of_other(&wide, 1), []);
    }

    /// The work has a bound that is counted and not timed, and what lies behind it is a sign.
    #[test]
    fn the_work_of_a_text_is_bounded() {
        use crate::trace::WORK;
        let ground = Ground::default();
        let nested = |n: usize| {
            (0..n).fold("ls".to_string(), |inner, _| {
                format!("for a in 1 2 3; do {inner}; done")
            })
        };
        let calls: String = (0..14)
            .map(|n| format!("f{n}() {{ f{} ; f{} ; f{}; }}\n", n + 1, n + 1, n + 1))
            .collect();
        let doubles = format!("x=ab\n{}", "x=$x$x\n".repeat(400));
        let many: String = (0..400)
            .map(|n| format!("if a; then v{n}=1; else v{n}=2; fi\n"))
            .collect();
        let ways = format!("for a in {}; do\necho $a$a $a $a $a\ndone", "1 ".repeat(60));
        for (text, cut) in [
            (nested(12), false),
            (format!("{calls}f14() {{ ls; }}\nf0\n"), true),
            (doubles, false),
            (many, false),
            (ways, false),
            ("ls\n".repeat(5_000), false),
            ("ls\n".repeat(MOST_TEXT / 3), true),
        ] {
            let traced = trace(&text, 1, &ground);
            // A text is read whole before it is followed, which its length bounds.
            assert!(
                traced.work <= WORK + MOST_TEXT / 8,
                "{:.60} {}",
                text,
                traced.work
            );
            assert!(traced.runs.len() <= WORK);
            let found = look(&text, 1, &ground);
            assert_eq!(!found.is_empty(), cut, "{:.40} {}", text, traced.work);
        }
        let long = "ls\n".repeat(MOST_TEXT / 3 + 1);
        assert_eq!(does(&of_shell(&long, 1)), [UNREAD]);
    }
}
