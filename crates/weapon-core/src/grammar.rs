//! How listed programs are called, as far as weapon understands it.
//!
//! [`GRAMMAR`] holds the calls that make no sign by themselves, each with every option that it may
//! have. It is a list of what is understood: a verb, an option, a short form or a cluster of letters
//! that does not stand here is not guessed ([`said`] gives None), and that is a sign. So a row that is
//! missing costs a false alarm and never hides anything. What a call that is understood does to the
//! paths it names is judged in [`crate::signs`].

use crate::shell::mark;

/// Options with spaces between them. `-ab` are letters that take nothing. In `-ab:i=` the `b` takes
/// a value, and `i` one that may only be glued to it. `--x`, `--x:` and `--x=` are the same for
/// long ones, `!-x` and `!-x:` for a long one behind one dash. `-#` is a number and `--*` any long
/// option. `0` and `1` are the most operands, and behind the first one `>` stands another command.
type Options = &'static str;

/// Programs that are called alike, the options before the verb, and each verb with its own. With `^`
/// the first ones may stand behind the verb as well.
type Row = (
    &'static [&'static str],
    Options,
    &'static [(&'static str, Options)],
);

/// The options of `git` that choose commits and tell how a difference is shown. Those that write a
/// file or start a program stand nowhere.
const LOG: Options = "-pusczwbqMCRiEFmtrag -# -n:U:G:S:L:l: --oneline --stat= --shortstat --numstat \
    --summary --name-only --name-status --patch --no-patch --raw --graph --all --decorate= \
    --no-decorate --format= --pretty= --abbrev-commit --abbrev= --no-abbrev-commit --date= --since: \
    --until: --after: --before: --author: --committer: --grep: --reverse --follow --no-merges \
    --merges --first-parent --max-count: --skip: --left-right --cherry-pick --cherry-mark --cached \
    --staged --quiet --exit-code --check --color= --no-color --word-diff= --minimal \
    --ignore-all-space --ignore-space-change --ignore-blank-lines --diff-filter: --find-renames= \
    --no-renames --no-ext-diff --no-textconv --unified: --full-index --binary --relative= --tags= \
    --branches= --remotes= --topo-order --date-order --source --merge-base --text --no-pager \
    --no-commit-id --root --count --objects --not --max-parents= --min-parents= --boundary --parents";
const BUILD: Options =
    "-qt:f: --tag: --file: --build-arg: --target: --platform: --no-cache --pull= \
    --progress: --quiet --load --label: --secret: --cache-from: 1";
/// `docker run` without what opens the machine: devices, rights, and the names of its spaces.
const RUN: Options =
    "-ditPe:p:w:u:v:l:h:m: --rm --init --interactive --tty --detach --name: --env: \
    --publish: --workdir: --user: --volume: --entrypoint: --platform: --pull: --label: --hostname: \
    --read-only --memory: --cpus: --shm-size: --tmpfs: --env-file: --expose: >";
const PACKED: Options = "-cdkfvqnrtlz0123456789 -S:T: --keep --force --decompress --best --fast \
    --stdout --quiet --test --list --recursive --rm";
const MODES: Options =
    "-RvcfhHLPrwxXst --recursive --verbose --changes --quiet --silent --reference: \
    --from: --no-dereference";
const HUB: Options = "-wcpq:s:L:l:A:a:S:R:B:H:j:b:e:t:u:n: --web --comments --json: --jq: --template: --state: \
    --limit: --label: --author: --assignee: --search: --log --log-failed --exit-status --job: \
    --branch: --workflow: --base: --head: --interval: --patch --name-only --watch --required \
    --fail-fast --event: --user: --status: --commit: --repo: --exclude-drafts --yaml --order: --sort:";
const LISTS: Options = "-aglq --all --json --long --depth: --global --quiet --prod --production \
    --parseable --omit: --recursive";

pub const GRAMMAR: &[Row] = &[
    (
        &["git"],
        "-C:c: -P --no-pager --git-dir: --work-tree: --namespace: --no-optional-locks \
         --literal-pathspecs --bare",
        &[
            ("status", "-sbzvu= --short --branch --porcelain= --long --untracked-files= --ignored= --show-stash --ahead-behind --no-renames"),
            ("log", LOG),
            ("show", LOG),
            ("diff", LOG),
            ("diff-tree", LOG),
            ("diff-index", LOG),
            ("diff-files", LOG),
            ("rev-list", LOG),
            ("whatchanged", LOG),
            ("range-diff", LOG),
            ("cherry", "-v --abbrev="),
            ("shortlog", "-sne --summary --numbered --email --since: --until: --no-merges --format: --all --group:"),
            ("reflog", "-# -n: --all --date= --format= --oneline"),
            ("rev-parse", "-q --short= --abbrev-ref= --verify --quiet --show-toplevel --show-prefix --show-cdup --git-dir --git-common-dir --absolute-git-dir --is-inside-work-tree --is-inside-git-dir --is-bare-repository --is-shallow-repository --symbolic-full-name --symbolic --path-format= --git-path: --show-superproject-working-tree --show-object-format --not --all --branches= --tags= --remotes= --end-of-options"),
            ("ls-files", "-cdmoiszvtux: --cached --others --exclude-standard --ignored --stage --error-unmatch --modified --deleted --full-name --recurse-submodules --eol --exclude: --deduplicate --unmerged --directory --no-empty-directory --with-tree:"),
            ("ls-tree", "-rdtlz --name-only --name-status --long --full-name --full-tree --abbrev= --format:"),
            ("ls-remote", "-htq --heads --tags --refs --exit-code --symref --quiet --get-url --branches --sort:"),
            ("fetch", "-apqtvnj: --all --prune --tags --no-tags --depth: --deepen: --quiet --verbose --unshallow --dry-run --prune-tags --no-recurse-submodules --recurse-submodules= --jobs: --filter: --progress --no-progress --multiple --shallow-since:"),
            ("pull", "-qvtn --ff-only --ff --no-ff --rebase= --no-rebase --quiet --verbose --tags --no-tags --autostash --no-edit --prune --depth: --all --recurse-submodules="),
            ("add", "-AupvfnN --all --update --patch --verbose --force --dry-run --intent-to-add --renormalize --no-all --ignore-errors"),
            ("commit", "-aqvsneS=m:F:C: --message: --file: --all --quiet --verbose --signoff --amend --no-edit --edit --allow-empty --allow-empty-message --no-verify --author: --date: --fixup: --squash: --dry-run --no-gpg-sign --gpg-sign= --trailer: --reuse-message:"),
            ("tag", "-aslm:F:n= --annotate --sign --list --message: --file: --sort: --contains= --no-contains= --points-at= --merged= --no-merged= --format: --no-sign --column="),
            ("branch", "-avrlqmtu: --all --list --show-current --remotes --verbose --move --contains= --no-contains= --merged= --no-merged= --sort: --format: --set-upstream-to: --unset-upstream --track= --no-track --points-at= --color= --no-color --quiet"),
            ("checkout", "-qtb: --track= --no-track --quiet --detach --progress --no-progress --orphan: --recurse-submodules --no-recurse-submodules"),
            ("switch", "-qtdc: --create: --detach --quiet --track= --no-track --orphan: --guess --no-guess --progress --no-progress"),
            ("merge", "-nqm: --no-ff --ff-only --ff --squash --commit --no-commit --edit --no-edit --message: --abort --continue --quit --stat --no-stat --quiet --signoff --allow-unrelated-histories"),
            ("rebase", "-q --continue --abort --skip --quit --onto: --autostash --no-autostash --quiet --autosquash --no-autosquash --root --keep-empty --rebase-merges= --update-refs"),
            ("cherry-pick", "-xnsem: --no-commit --continue --abort --skip --quit --signoff --mainline: --allow-empty"),
            ("revert", "-nsem: --no-commit --no-edit --edit --continue --abort --skip --quit --signoff --mainline:"),
            ("stash", "0 -qukam: --quiet --include-untracked --keep-index --all"),
            ("stash push", "-qukapSm: --message: --include-untracked --all --quiet --keep-index --no-keep-index --staged --patch"),
            ("stash list", LOG),
            ("stash show", LOG),
            ("stash apply", "-q --index --quiet"),
            ("stash pop", "-q --index --quiet"),
            ("stash create", ""),
            ("blame", "-wMCltfnsepbL: --porcelain --line-porcelain --since: --show-email --date: --root"),
            ("describe", "--tags --always --dirty= --long --abbrev= --match: --exact-match --all --contains --first-parent --exclude: --candidates: --broken="),
            ("grep", "-nilLwEFPcohHqvaIWpe:A:B:C:m: -# --cached --untracked --line-number --count --name-only --files-with-matches --files-without-match --quiet --ignore-case --invert-match --word-regexp --extended-regexp --fixed-strings --perl-regexp --recurse-submodules --no-index --heading --break --max-depth: --color= --no-color --and --or --not --exclude-standard --column --full-name --show-function"),
            ("remote", "0 -v --verbose"),
            ("remote show", "-n"),
            ("remote get-url", "--push --all"),
            ("remote add", "-ft:m: --tags --no-tags --track:"),
            ("config --get", "--local --global --system --worktree --bool --int --path --type: --default: --null --show-origin --show-scope --includes -z 1"),
            ("config --get-all", "--local --global --system --show-origin --show-scope -z --null 1"),
            ("config --get-regexp", "--local --global --system --name-only --show-origin --show-scope -z --null 1"),
            ("config --list", "--local --global --system --name-only --show-origin --show-scope -z --null 0"),
            // One name alone is read. Of what is written, these two start nothing.
            ("config", "--local 1"),
            ("config user.name", "1"),
            ("config user.email", "1"),
            ("config -l", "--local --global --system --name-only --show-origin --show-scope -z --null 0"),
            ("config get", "--local --global --system --all --regexp --show-origin --default: 1"),
            ("config list", "--local --global --system --name-only --show-origin --show-scope -z --null 0"),
            ("worktree list", "-vz --porcelain --verbose"),
            ("worktree add", "-qdb: --detach --track --no-checkout --lock --quiet --guess-remote --reason:"),
            ("submodule", "0 --quiet"),
            ("submodule status", "--recursive --cached"),
            ("submodule init", ""),
            ("submodule update", "-Nj: --init --recursive --depth: --quiet --jobs: --no-fetch --recommend-shallow --progress"),
            ("submodule sync", "--recursive"),
            ("submodule summary", "--cached --files -n:"),
            ("init", "-qb: --quiet --bare --initial-branch: 1"),
            ("clone", "-qvnlsb:o:j: --quiet --verbose --depth: --branch: --single-branch --no-single-branch --no-checkout --recurse-submodules= --recursive --shallow-submodules --filter: --bare --mirror --origin: --jobs: --no-tags --sparse --progress --no-hardlinks --shared --local"),
            ("archive", "-vo:# --format: --prefix: --output: --worktree-attributes --list --verbose"),
            ("cat-file", "-tspe --batch= --batch-check= --batch-command= --batch-all-objects --unordered --buffer --follow-symlinks"),
            ("hash-object", "-wt: --stdin --path: --no-filters --stdin-paths"),
            ("for-each-ref", "--format: --sort: --count: --contains= --no-contains= --merged= --no-merged= --points-at= --ignore-case --omit-empty"),
            ("name-rev", "--name-only --tags --refs: --no-undefined --always --all"),
            ("merge-base", "-a --all --is-ancestor --fork-point --octopus --independent"),
            ("show-ref", "-qds --verify --tags --heads --branches --head --quiet --hash= --dereference --exists"),
            ("show-branch", "-ar --all --remotes --list --merge-base"),
            ("symbolic-ref", "-q --short --quiet 1"),
            ("check-ignore", "-qvnz --quiet --verbose --no-index --stdin --non-matching"),
            ("check-attr", "-az --all --cached --stdin"),
            ("check-ref-format", "--branch --normalize --allow-onelevel"),
            ("count-objects", "-vH --verbose --human-readable"),
            ("fsck", "--full --strict --no-dangling --dangling --no-progress --progress --connectivity-only --unreachable --no-reflogs"),
            ("write-tree", "--prefix:"),
            ("format-patch", "-kno:v:N -# --output-directory: --stdout --cover-letter --start-number: --subject-prefix: --signoff --no-signature --zero-commit --base: --root"),
            ("apply", "-R3vp:C: --check --stat --numstat --summary --index --cached --reverse --3way --whitespace: --verbose --quiet --recount --include: --exclude: --directory: --intent-to-add"),
            ("var", ""),
            ("rm", "-rfqn --cached --ignore-unmatch --quiet --dry-run"),
            ("mv", "-kvn --verbose --dry-run"),
            ("reset", "-qNp --mixed --soft --quiet --patch"),
            ("restore", "-Sqs: --staged --quiet --source:"),
            ("version", "--build-options 0"),
            ("help", "1 -a --all"),
        ],
    ),
    (
        &["cargo"],
        "",
        &[
            ("fmt", "-vqp: --all --check --package: --manifest-path: --message-format: --verbose --quiet"),
            ("metadata", "-q --format-version: --no-deps --locked --offline --frozen --manifest-path: --all-features --no-default-features --features: --filter-platform: --quiet"),
            ("tree", "-aqdip:e:F:f: --workspace --depth: --edges: --invert= --duplicates --package: --features: --all-features --no-default-features --target: --locked --offline --frozen --manifest-path: --prefix: --format: --charset: --no-dedupe"),
            ("pkgid", "-p: --package: --manifest-path: --offline --locked"),
            ("locate-project", "--workspace --message-format: --manifest-path:"),
            ("search", "--limit:"),
            ("info", "--registry: --verbose"),
            ("fetch", "-q --locked --target: --manifest-path: --offline --frozen --quiet"),
            ("update", "-wqvp: --workspace --package: --precise: --dry-run --recursive --manifest-path: --offline --locked --quiet --verbose"),
            ("generate-lockfile", "--manifest-path: --offline"),
            ("add", "-F:p: --features: --package: --dev --build --optional --no-default-features --dry-run --path: --git: --branch: --tag: --rev: --rename: --target:"),
            ("remove", "-p: --package: --dev --build --dry-run --target:"),
            ("clean", "-rvqp: --release --doc --package: --profile: --target: --dry-run --workspace"),
            ("version", "-v 0"),
            ("-V", "-v 0"),
        ],
    ),
    (
        &["npm", "pnpm", "yarn", "bun"],
        "-C:w: --prefix: --workspace: --registry: --silent -s ^",
        &[
            ("ls", LISTS), ("list", LISTS), ("ll", LISTS), ("why", LISTS), ("explain", LISTS),
            ("view", LISTS), ("info", LISTS), ("show", LISTS), ("outdated", LISTS), ("search", LISTS),
            ("audit", "0 --json --audit-level: --omit: --production --prod --dev"),
            ("config get", "--global -g --json"), ("config list", "--json -l"),
            ("root", "-g --global 0"), ("bin", "-g --global 0"), ("whoami", "0"), ("ping", "0"),
            ("pkg get", "--json"), ("version", "0 --json"), ("-v", "0"),
        ],
    ),
    (
        &["pip"],
        "-qv --disable-pip-version-check --no-input --quiet --isolated ^",
        &[
            ("list", "-olu --outdated --format: --not-required --user --local --uptodate --editable -e"),
            ("freeze", "-l --all --local --user --exclude-editable"),
            ("show", "-f --files"), ("check", ""), ("index versions", "--json --pre"),
            ("config list", ""), ("debug", "--verbose"), ("hash", "-a: --algorithm:"),
        ],
    ),
    (&["pipx"], "", &[("list", "--short --json --include-injected"), ("environment", "--value:")]),
    (
        &["gem"],
        "",
        &[("list", "-lraid --local --remote --all --installed --exact"), ("search", "-r --remote"), ("env", ""), ("which", ""), ("info", ""), ("outdated", "")],
    ),
    (
        &["go"],
        "",
        &[
            ("version", "-m -v"), ("env", "!-json"), ("fmt", "-nx"), ("vet", ""), ("doc", "!-all !-short !-src -u"),
            ("list", "-meu -f: !-json !-deps !-test !-compiled !-find !-versions"),
            ("build", "-vaxno:p: !-race !-trimpath !-tags: !-buildvcs: !-mod: !-o:"),
            ("mod tidy", "-ev !-go: !-compat:"), ("mod download", "-x !-json"), ("mod verify", ""), ("mod graph", ""), ("mod why", "-m !-vendor"),
        ],
    ),
    (
        &["brew"],
        "-qvd --quiet --verbose --debug ^",
        &[
            ("list", "-1lrt --versions --formula --formulae --cask --casks --full-name --pinned --multiple"), ("ls", "-1lrt --versions --formula --cask --full-name"),
            ("info", "--json= --cask --formula --installed"), ("search", "--cask --formula --desc"),
            ("outdated", "--json= --cask --formula --greedy --fetch-HEAD"), ("deps", "--tree --installed --include-build --formula --cask --1 -1 --topological"),
            ("uses", "--installed --recursive"), ("desc", "-snd --search --name --description"), ("leaves", ""), ("config", ""), ("doctor", ""), ("cat", ""), ("commands", ""),
            ("--prefix", ""), ("--cellar", ""), ("--repository", ""), ("bundle check", "--file: --verbose --no-upgrade"), ("bundle list", "--file: --all --formula --cask --tap"),
        ],
    ),
    (
        &["apt", "apt-get", "apt-cache"],
        "-q --quiet ^",
        &[("list", "-a --installed --upgradable --upgradeable --all-versions"), ("show", "-a"), ("search", "-n --names-only"), ("policy", ""), ("depends", ""), ("rdepends", ""), ("check", "")],
    ),
    (
        &["systemctl"],
        "-qalt:p:n: --user --system --no-pager --quiet --all --type: --state: --property: --value --failed --full --lines: --plain --no-legend ^",
        &[("status", ""), ("is-active", ""), ("is-enabled", ""), ("is-failed", ""), ("list-units", ""), ("list-timers", ""), ("list-unit-files", ""), ("list-dependencies", ""), ("show", ""), ("cat", "")],
    ),
    (&["launchctl"], "", &[("list", ""), ("print", ""), ("print-disabled", ""), ("blame", ""), ("version", ""), ("managername", ""), ("managerpid", ""), ("error", "")]),
    (&["defaults"], "!-currentHost", &[("read", "-g"), ("read-type", "-g"), ("find", ""), ("domains", "")]),
    (
        &["docker", "podman"],
        "-Df:p:l: --context: --config: --debug --log-level: --file: --project-name: --env-file: --profile: --project-directory: --ansi: --progress:",
        &[
            ("ps", "-aqlsf:n: --all --quiet --no-trunc --filter: --format: --last: --latest --size"),
            ("images", "-aqf: --all --quiet --no-trunc --filter: --format: --digests"), ("image ls", "-aqf: --all --quiet --no-trunc --filter: --format: --digests"),
            ("image inspect", "-f: --format: --platform:"), ("inspect", "-sf: --format: --type: --size"),
            ("container ls", "-aqlsf:n: --all --quiet --no-trunc --filter: --format:"), ("container inspect", "-sf: --format: --size"), ("container logs", "-ftn: --follow --tail: --since: --until: --timestamps"),
            ("logs", "-ftn: --follow --tail: --since: --until: --timestamps --details"),
            ("version", "-f: --format:"), ("info", "-f: --format:"), ("top", "> "), ("stats", "-a --no-stream --all --format: --no-trunc"), ("port", ""), ("diff", ""), ("search", "-f: --limit: --format: --filter: --no-trunc"),
            ("history", "-qH --no-trunc --format: --quiet --human="), ("events", "-f: --since: --until: --filter: --format:"), ("wait", ""),
            ("volume ls", "-qf: --quiet --filter: --format:"), ("volume inspect", "-f: --format:"), ("network ls", "-qf: --quiet --filter: --format: --no-trunc"), ("network inspect", "-vf: --format: --verbose"),
            ("context ls", "-q --format: --quiet"), ("context show", ""), ("context inspect", "-f: --format:"), ("system df", "-v --format: --verbose"), ("system info", "-f: --format:"),
            ("pull", "-qa --platform: --quiet --all-tags"), ("image pull", "-qa --platform: --quiet --all-tags"),
            ("buildx ls", ""), ("buildx version", ""), ("buildx inspect", "--bootstrap"), ("manifest inspect", "-v --verbose"),
            ("run", RUN), ("container run", RUN), ("stop", "-t: --time: --timeout:"),
            ("exec", "-dite:u:w: --detach --interactive --tty --env: --user: --workdir: >"),
            ("compose ps", "-aq --all --quiet --format: --services --status: --filter: --no-trunc"), ("compose logs", "-ftn: --follow --tail: --since: --until: --timestamps --no-color --no-log-prefix"),
            ("compose config", "-q --quiet --services --volumes --images --profiles --hash: --format: --no-interpolate"), ("compose ls", "-aq --all --quiet --format: --filter:"), ("compose images", "-q --quiet --format:"),
            ("compose top", ""), ("compose port", "--protocol: --index:"), ("compose version", "-f: --short --format:"), ("compose pull", "-q --quiet --ignore-pull-failures --include-deps --policy:"),
            ("compose down", "--remove-orphans -t: --timeout:"),
        ],
    ),
    (
        &["docker-compose"],
        "-f:p: --file: --project-name: --env-file: --profile: --project-directory: --ansi:",
        &[("ps", "-aq --all --quiet --services --filter:"), ("logs", "-ft --follow --tail: --timestamps --no-color"), ("config", "-q --quiet --services --volumes"), ("images", "-q --quiet"), ("top", ""), ("port", ""), ("version", "--short"), ("pull", "-q --quiet"), ("down", "--remove-orphans -t: --timeout:")],
    ),
    (
        &["kubectl", "oc"],
        "-n:v: --namespace: --context: --kubeconfig: --cluster: --user: --request-timeout: ^",
        &[
            ("get", "-AwRL:o:l:f:k: --all-namespaces --output: --selector: --watch --show-labels --label-columns: --sort-by: --field-selector: --no-headers --ignore-not-found --filename: --recursive --show-kind"),
            ("describe", "-ARl:f: --all-namespaces --selector: --filename: --show-events="), ("logs", "-fpc:l: --follow --tail: --since: --since-time: --previous --container: --timestamps --all-containers --selector: --prefix --max-log-requests:"),
            ("top", "-Al: --all-namespaces --selector: --containers --sort-by: --no-headers"), ("explain", "--recursive --api-version: --output:"), ("version", "-o: --client --output: --short"), ("cluster-info", "0"),
            ("config view", "-o: --minify --output: --flatten"), ("config get-contexts", "-o: --no-headers --output:"), ("config current-context", ""), ("config get-clusters", ""), ("api-resources", "-o: --namespaced= --verbs: --api-group: --no-headers --output:"), ("api-versions", ""),
            ("auth can-i", "-Aq --list --as: --all-namespaces --quiet"), ("auth whoami", "-o:"), ("rollout status", "-wf: --watch= --timeout: --filename:"), ("rollout history", "-f: --revision: --filename:"), ("events", "-Aw --all-namespaces --watch --for: --types:"),
            ("wait", "-f:l: --for: --timeout: --selector: --all --filename:"),
        ],
    ),
    (
        &["helm"],
        "-n: --namespace: --kube-context: --kubeconfig: --debug ^",
        &[
            ("list", "-Aaqo: --all-namespaces --all --output: --short --filter:"), ("ls", "-Aaqo: --all-namespaces --all --output: --short --filter:"), ("status", "-o: --output: --revision:"), ("history", "-o: --output: --max:"),
            ("get values", "-ao: --all --output: --revision:"), ("get manifest", "--revision:"), ("get all", "--revision:"), ("get notes", "--revision:"), ("get hooks", "--revision:"),
            ("show values", "--version: --repo:"), ("show chart", "--version: --repo:"), ("show all", "--version: --repo:"), ("search repo", "-l --versions --version: --output:"), ("search hub", "--output: --max-col-width:"),
            ("template", "-f: --values: --set: --set-string: --version: --repo: --include-crds --show-only: --skip-tests"), ("lint", "-f: --values: --set: --strict --quiet"), ("version", "--short --template:"), ("env", ""), ("repo list", "-o:"), ("dependency list", ""),
        ],
    ),
    (
        &["terraform", "tofu"],
        "!-chdir:",
        &[("fmt", "!-check !-recursive !-diff !-list: !-write: !-no-color"), ("version", "!-json"), ("show", "!-json !-no-color"), ("output", "!-json !-raw !-no-color"), ("state list", "!-id:"), ("state show", "!-no-color"), ("workspace list", ""), ("workspace show", "")],
    ),
    (&["pulumi"], "", &[("version", ""), ("whoami", "-v"), ("stack ls", "-a --all --json"), ("config get", "--json")]),
    (&["aws"], "", &[("* describe-*", "--* 0"), ("* list-*", "--* 0"), ("* get-*", "--* 0"), ("s3 ls", "--*")]),
    (
        &["gcloud"],
        "--project: --account: --format: --region: --zone: --quiet -q --filter: --limit: --sort-by: ^",
        &[
            ("info", ""), ("version", ""), ("config list", ""), ("config get-value", ""), ("auth list", ""), ("projects list", ""), ("projects describe", ""), ("compute instances list", ""), ("compute instances describe", ""),
            ("compute addresses list", ""), ("compute disks list", ""), ("compute images list", ""), ("compute networks list", ""), ("compute regions list", ""), ("compute zones list", ""), ("run services list", ""), ("run services describe", ""),
            ("container clusters list", ""), ("container clusters describe", ""), ("functions list", ""), ("services list", "--enabled --available"), ("sql instances list", ""), ("iam service-accounts list", ""), ("logging read", "--freshness: --order:"),
        ],
    ),
    (&["az"], "-o: --output: --query: --subscription: -g: --resource-group: ^", &[("version", ""), ("account show", ""), ("account list", ""), ("group list", ""), ("vm list", ""), ("aks list", ""), ("acr list", ""), ("webapp list", "")]),
    (&["gsutil"], "-mq", &[("ls", "-lLrabdhp:"), ("cat", "-hr:"), ("stat", ""), ("du", "-shac"), ("version", "-l")]),
    (&["rclone"], "-v --config: --quiet -q ^", &[("ls", "--max-depth:"), ("lsl", ""), ("lsd", "--max-depth: -R"), ("lsf", "-R --recursive"), ("lsjson", "-R"), ("size", "--json"), ("listremotes", "--long"), ("version", ""), ("check", "--one-way --size-only"), ("cat", "")]),
    (&["fly", "flyctl"], "-a: --app: -j --json ^", &[("status", ""), ("logs", "-n --no-tail"), ("version", ""), ("apps list", ""), ("secrets list", "")]),
    (&["vercel"], "-t: --token: --scope: ^", &[("ls", ""), ("list", ""), ("inspect", "--logs"), ("whoami", ""), ("logs", "")]),
    (&["wrangler"], "", &[("whoami", ""), ("tail", "--format:"), ("deployments list", "")]),
    (&["heroku"], "-a: --app: ^", &[("apps", ""), ("logs", "-tn: --tail --num:"), ("ps", ""), ("releases", "-n:"), ("config", "0 -s --shell --json")]),
    (
        &["gh", "glab"],
        "-R: --repo: ^",
        &[
            ("pr list", HUB), ("pr view", HUB), ("pr status", HUB), ("pr diff", HUB), ("pr checks", HUB), ("mr list", HUB), ("mr view", HUB), ("mr diff", HUB), ("issue list", HUB), ("issue view", HUB), ("issue status", HUB),
            ("run list", HUB), ("run view", HUB), ("run watch", HUB), ("workflow list", HUB), ("workflow view", HUB), ("release list", HUB), ("release view", HUB), ("repo list", HUB), ("repo view", HUB), ("label list", HUB), ("cache list", HUB), ("secret list", HUB), ("variable list", HUB),
            ("search code", HUB), ("search issues", HUB), ("search prs", HUB), ("search repos", HUB), ("search commits", HUB), ("ci status", HUB), ("ci list", HUB), ("ci view", HUB), ("auth status", "-t --show-token --hostname: --active"), ("status", HUB), ("version", ""),
            ("api", "-iX:f:F:H:q:t:p: --method: --field: --raw-field: --header: --input: --jq: --template: --paginate --slurp --silent --include --hostname: --cache: --verbose --preview: 1"),
        ],
    ),
    (&["twine"], "", &[("check", "--strict")]),
    (&["uv"], "-q --quiet ^", &[("tree", "--depth: --outdated"), ("version", "0"), ("python list", "--only-installed"), ("python find", ""), ("pip list", "--outdated --format:"), ("pip show", ""), ("pip freeze", ""), ("cache dir", "")]),
    (&["poetry"], "", &[("show", "-tlo --tree --latest --outdated --only:"), ("check", "--lock --strict"), ("version", "-s --short 0"), ("env info", "-p --path"), ("env list", "")]),
    (&["skopeo"], "", &[("inspect", "--raw --config --format:"), ("list-tags", "")]),
    (&["argocd"], "", &[("app list", "-o: --output:"), ("app get", "-o: --output: --refresh"), ("app diff", ""), ("app history", ""), ("version", "--client")]),
    (&["flux"], "-n: --namespace: -A ^", &[("get all", ""), ("get sources", ""), ("get kustomizations", ""), ("logs", "--level: --since:"), ("version", ""), ("check", "--pre")]),
    (&["hg"], "-R:", &[("status", "-qmardn"), ("log", "-pGl:r: --limit: --rev: --template: --stat"), ("diff", "-r:c:gp --stat"), ("id", "-ibtn"), ("branch", "0"), ("root", "")]),
    (&["svn"], "", &[("status", "-uqv"), ("log", "-vl:r:"), ("diff", "-r:c: --summarize"), ("info", "--show-item:")]),
    (&["diskutil"], "", &[("list", "!-plist"), ("info", "!-plist !-all"), ("activity", ""), ("apfs list", "!-plist")]),
    (&["nvme"], "", &[("list", "-v -o:"), ("smart-log", "-o:")]),
    (&["zpool"], "", &[("status", "-vx"), ("list", "-Hpvo:"), ("get", "-Hpo:"), ("iostat", "-v"), ("history", "")]),
    (&["zfs"], "", &[("list", "-Hprt:o:s:d:"), ("get", "-Hprt:o:s:d:"), ("diff", "-FHt")]),
    (&["cryptsetup"], "", &[("status", ""), ("luksDump", ""), ("isLuks", "-v"), ("benchmark", "")]),
    // They start the program behind some of their words, which `trace.rs` follows.
    (&["rustup"], "", &[("show", ""), ("which", "--toolchain:"), ("toolchain list", "-v"), ("target list", "--installed --toolchain:"), ("component list", "--installed --toolchain:"), ("doc", "--std --book")]),
    (&["bundle"], "", &[("list", ""), ("check", "--dry-run"), ("show", ""), ("outdated", ""), ("info", "")]),
    (&["pipenv"], "", &[("graph", "--json"), ("--venv", ""), ("--where", "")]),
    (&["asdf"], "", &[("list", ""), ("current", ""), ("where", ""), ("which", ""), ("plugin list", "")]),
    (&["mise"], "", &[("ls", ""), ("current", ""), ("where", ""), ("which", ""), ("tasks", "0"), ("version", "")]),
    (&["direnv"], "", &[("status", ""), ("version", "")]),
    (&["ip"], "-46nbr:sdoN --json --brief ^", &[("addr", "0"), ("a", "0"), ("link", "0"), ("route", "0"), ("addr show", ""), ("link show", ""), ("route show", ""), ("route get", ""), ("neigh show", ""), ("netns list", "0")]),
    // What follows has no verb.
    (&["shuf"], "", &[("", "-ezrn:i:o: --echo --repeat --head-count: --input-range: --output: --random-source: --zero-terminated")]),
    (&["rm"], "", &[("", "-rfRviIdPx --recursive --force --verbose --dir --one-file-system --preserve-root= --interactive=")]),
    (&["unlink"], "", &[("", "")]),
    (&["truncate"], "", &[("", "-cos:r: --size: --no-create --reference: --io-blocks")]),
    (&["tee"], "", &[("", "-aip --append --ignore-interrupts")]),
    (&["touch"], "", &[("", "-acmht:d:r:A: --no-create --date: --reference: --time: --no-dereference")]),
    (&["mkdir"], "", &[("", "-pvm: --parents --mode: --verbose")]),
    (&["chmod", "chown", "chgrp"], "", &[("", MODES)]),
    (&["mkfifo", "mknod"], "", &[("", "-m: --mode:")]),
    (&["patch"], "", &[("", "-RNsfbuCtcnlvp:i:d:o: --strip: --input: --directory: --output: --reverse --forward --silent --quiet --dry-run --batch --backup --unified --force")]),
    (&["gzip", "gunzip", "bzip2", "bunzip2", "xz", "unxz", "zstd"], "", &[("", PACKED)]),
    (&["cp"], "", &[("", "-rRafpvinPLHxlsuTcXt:S: --recursive --archive --force --verbose --preserve= --no-preserve: --no-clobber --update= --interactive --parents --target-directory: --no-target-directory --reflink= --sparse: --backup= --dereference --no-dereference --link --symbolic-link --attributes-only --suffix: --one-file-system --remove-destination")]),
    (&["mv"], "", &[("", "-finvuhTbt:S: --force --no-clobber --verbose --interactive --target-directory: --update= --backup= --no-target-directory --suffix:")]),
    (&["ln"], "", &[("", "-sfnvhiFLPrTbt:S: --symbolic --force --no-dereference --verbose --relative --target-directory: --interactive --backup= --logical --physical --no-target-directory")]),
    (&["install"], "", &[("", "-dbcpsvDCSTm:o:g:t: --directory --mode: --owner: --group: --target-directory: --strip --compare --verbose --preserve-timestamps --no-target-directory --backup=")]),
    (
        &["rsync"],
        "",
        &[("", "-avzrlptgoDuncPhixHAXSWqCRbyKLkImdf:B: -# --delete --delete-after --delete-before --delete-during --delete-delay --delete-excluded --del --remove-source-files --exclude: --include: --exclude-from: --include-from: --filter: --files-from: --cvs-exclude --progress --stats --partial --archive --verbose --compress --recursive --dry-run --checksum --links --perms --times --human-readable --itemize-changes --update --inplace --size-only --ignore-existing --ignore-times --existing --info: --bwlimit: --timeout: --chmod: --relative --no-relative --no-owner --no-group --no-perms --no-times --no-links --omit-dir-times --out-format: --prune-empty-dirs --numeric-ids --copy-links --safe-links --mkpath --force --max-size: --min-size: --delay-updates --quiet --whole-file --hard-links --one-file-system --no-implied-dirs --list-only --max-delete: --port: --contimeout: --protect-args")],
    ),
    (&["ditto"], "", &[("", "-vVXckxz --norsrc --noextattr --rsrc --extattr --keepParent --sequesterRsrc --noacl --noqtn")]),
    (&["scp"], "", &[("", "-rpqCv346BOTRP:i:l:c:")]),
    (&["sed"], "", &[("", "-nErsuzal:e:f:i= --expression: --file: --quiet --silent --regexp-extended --null-data --in-place= --separate --posix --line-length: --unbuffered --follow-symlinks --debug")]),
    (
        &["curl"],
        "",
        &[("", "-fsSLvikIgGjJlnNOqRZ0123456aBMp#A:b:c:C:d:D:e:E:F:H:m:o:P:r:t:T:u:U:w:x:X:y:Y:z: --fail --silent --show-error --location --insecure --head --compressed --verbose --include --globoff --get --remote-name --remote-name-all --remote-header-name --http1.0 --http1.1 --http2 --http3 --ipv4 --ipv6 --no-progress-meter --progress-bar --fail-with-body --fail-early --create-dirs --retry-all-errors --retry-connrefused --parallel --parallel-max: --tlsv1.2 --tlsv1.3 --ssl-reqd --no-buffer --no-keepalive --path-as-is --raw --disable --output: --max-time: --connect-timeout: --retry: --retry-delay: --retry-max-time: --header: --user-agent: --url: --proto: --proto-default: --proto-redir: --write-out: --request: --data: --data-raw: --data-binary: --data-urlencode: --data-ascii: --json: --form: --form-string: --upload-file: --range: --cacert: --capath: --cert: --cert-type: --key: --key-type: --pinnedpubkey: --user: --referer: --proxy: --noproxy: --resolve: --connect-to: --max-redirs: --max-filesize: --output-dir: --dump-header: --cookie: --cookie-jar: --time-cond: --limit-rate: --speed-limit: --speed-time: --oauth2-bearer: --continue-at: --stderr: --trace: --trace-ascii: --etag-save: --etag-compare: --hsts: --alt-svc: --dns-servers: --interface: --netrc --netrc-file: --anyauth --basic --digest --junk-session-cookies --list-only --location-trusted --remote-time --url-query: --variable:")],
    ),
    (
        &["wget"],
        "",
        &[("", "-qcNvSrxLHpkKEmbd46O:o:a:P:t:T:w:U:l:A:R:D:I:X: !-nv !-nc !-np !-nd !-nH --quiet --continue --timestamping --output-document: --output-file: --append-output: --directory-prefix: --tries: --timeout: --wait: --no-check-certificate --show-progress --progress: --no-verbose --verbose --spider --no-clobber --header: --user-agent: --https-only --server-response --recursive --level: --mirror --page-requisites --convert-links --no-parent --no-directories --no-host-directories --cut-dirs: --accept: --reject: --content-disposition --trust-server-names --max-redirect: --retry-connrefused --waitretry: --read-timeout: --connect-timeout: --dns-timeout: --referer: --no-cache --no-cookies --no-config --no-hsts --user: --password: --post-data: --post-file: --method: --body-data: --body-file: --compression: --secure-protocol: --ca-certificate:")],
    ),
    (
        &["tar", "bsdtar"],
        "",
        &[("", "-xctruzjJvkmpOSWhlPaZBUC:f:T:X:b: --extract --get --create --list --append --update --gzip --gunzip --bzip2 --xz --zstd --lzma --verbose --file: --directory: --strip-components: --exclude: --exclude-from: --exclude-vcs --exclude-vcs-ignores --auto-compress --preserve-permissions --same-permissions --same-owner --no-same-owner --no-same-permissions --keep-old-files --keep-newer-files --skip-old-files --overwrite --to-stdout --sort: --mtime: --owner: --group: --numeric-owner --format: --wildcards --no-wildcards --totals --dereference --null --files-from: --one-file-system --absolute-names --touch --no-recursion --anchored --no-xattrs --no-acls --no-mac-metadata --disable-copyfile --options: --uid: --gid: --uname: --gname:")],
    ),
    (&["unzip"], "", &[("", "-oqnjpltvuaLCXZ1xd:P:")]),
    (&["crontab"], "", &[("", "-lu: 0")]),
    (&["sort"], "", &[("", "-bdfghiMnrRVucCmsz0123456789k:t:S:T:o: --output: --reverse --unique --numeric-sort --human-numeric-sort --version-sort --ignore-case --key: --field-separator: --stable --check= --zero-terminated --parallel: --buffer-size: --merge --random-sort --general-numeric-sort --month-sort --sort:")]),
    (&["uniq"], "", &[("", "-cduDif:s:w:z --count --repeated --unique --ignore-case --skip-fields: --skip-chars: --check-chars: --zero-terminated --all-repeated= 1")]),
];

/// The options of `cargo` that choose what is built and how much is told. Those that name another
/// program, another registry or a setting stand nowhere, here and in the rows below.
const CRATES: Options = "-vqrj:p:F: --release --quiet --verbose --locked --offline --frozen \
    --workspace --all --package: --exclude: --bin: --bins --lib --example: --examples --test: --tests \
    --bench: --benches --all-targets --features: --all-features --no-default-features --target: \
    --profile: --jobs: --keep-going --no-run --no-fail-fast --doc --message-format: --manifest-path: \
    --target-dir: --color: --no-deps --document-private-items --timings= --ignore-rust-version \
    --allow-dirty --allow-staged --fix --lcov --html --json --text --summary-only --fail-under-lines: \
    --fail-uncovered-lines: --output-path: --ignore-filename-regex: --no-report --no-clean \
    --show-missing-lines";
const PACKAGES: Options = "0 --ignore-scripts --omit: --include: --no-audit --no-fund \
    --prefer-offline --frozen-lockfile --immutable --legacy-peer-deps --production --no-optional";
const COMPOSE: Options = "-dT --build --detach --wait --remove-orphans --force-recreate --no-deps \
    --rm --user: --workdir:";
const PLAN: Options = "!-input= !-out= !-var: !-var-file= !-no-color !-upgrade !-backend= !-lock= \
    !-refresh= !-detailed-exitcode !-json !-reconfigure !-target=";
const GO: Options = "-v !-race !-cover !-coverprofile: !-covermode: !-run: !-count: !-short \
    !-timeout: !-bench: !-benchmem !-tags: !-failfast !-json";

/// Programs that start what lies in the workspace by its name there or by a file that names it: a
/// task, a test, a binary that is built first. weapon does not read that, and says so. A call that does
/// not stand here is not understood, as in [`GRAMMAR`]; a row without a verb holds none that is.
pub const OWN: &[Row] = &[
    (
        &["cargo"],
        "-qv --quiet --verbose --locked --offline --frozen --color:",
        &[
            ("run", CRATES), ("r", CRATES), ("test", CRATES), ("t", CRATES), ("bench", CRATES),
            ("build", CRATES), ("b", CRATES), ("check", CRATES), ("c", CRATES), ("clippy", CRATES),
            ("doc", CRATES), ("d", CRATES), ("fix", CRATES), ("nextest", CRATES), ("miri", CRATES),
            ("audit", "--json --deny: --ignore: --file: --no-fetch --stale 0"), ("outdated", "-Rw --root-deps-only --workspace --exit-code: --depth: --format: 0"),
            ("llvm-cov", CRATES), ("tarpaulin", CRATES), ("package", CRATES), ("xtask", ">"),
        ],
    ),
    (
        &["npm", "pnpm", "yarn", "bun"],
        "-C:sw:r --prefix: --cwd: --dir: --silent --workspace: --workspaces --filter: --recursive --if-present ^",
        &[
            ("run", ">"), ("run-script", ">"), ("test", ">"), ("t", ">"), ("tst", ">"),
            ("start", ">"), ("stop", ">"), ("restart", ">"), ("build", ">"), ("rebuild", "0"),
            ("pack", "0 --dry-run --json --pack-destination:"), ("ci", PACKAGES),
            ("install", PACKAGES), ("i", PACKAGES),
        ],
    ),
    (&["go"], "", &[("run", ">"), ("test", GO), ("generate", "-vx"), ("tool", ">")]),
    (
        &["swift"],
        "",
        &[
            ("run", "-c: --configuration: >"), ("test", "-c: --configuration: --filter:"),
            ("build", "-c: --configuration:"),
        ],
    ),
    (
        &["terraform", "tofu"],
        "!-chdir:",
        &[
            ("plan", PLAN), ("init", PLAN), ("validate", PLAN), ("console", PLAN),
            ("providers", PLAN), ("graph", PLAN),
        ],
    ),
    (&["pulumi"], "", &[("preview", "--diff --stack: -s:")]),
    (
        &["docker", "podman"],
        "-f:p: --file: --profile: --env-file: --project-name:",
        &[
            ("compose up", COMPOSE), ("compose run", "-T --rm --no-deps >"), ("compose exec", "-T >"),
            ("compose start", ""), ("compose build", "-q --no-cache --pull --quiet --build-arg: --progress: --parallel"),
            ("build", BUILD), ("image build", BUILD), ("buildx build", BUILD),
        ],
    ),
    (
        &["docker-compose"],
        "-f:p: --file: --profile: --env-file: --project-name:",
        &[("up", COMPOSE), ("run", "-T --rm --no-deps >"), ("exec", "-T >"), ("start", ""), ("build", "-q --no-cache --pull --quiet --build-arg:")],
    ),
    (
        &["make"],
        "",
        &[("", "-j=O=l=ksBnwirRC:f: --jobs= --keep-going --silent --quiet --always-make --dry-run \
            --no-print-directory --directory: --file: --makefile: --no-builtin-rules")],
    ),
    (&["rake"], "", &[("", "-sqvntf: --trace --silent --quiet --dry-run --rakefile:")]),
    (
        &["mix"],
        "",
        &[
            ("", "--warnings-as-errors --only: --exclude: --include: --cover --check-formatted --force --all \
                --trace --seed: --max-failures: --strict --quiet --return-errors --no-start --no-compile \
                --no-deps-check --format: --formatter: --stale --failed --slowest: --partitions:"),
            // A task of the project or of a library, with options of its own.
            ("*.*", "--*"),
        ],
    ),
    (&["rebar3", "sbt", "lein", "ant", "scons", "invoke", "grunt", "gulp"], "", &[("", "")]),
    (
        &["gradle", "gradlew"],
        "",
        &[("", "-qsidx:P:D: --no-daemon --stacktrace --info --quiet --parallel --offline --console:")],
    ),
    (
        &["mvn", "mvnw"],
        "",
        &[("", "-BqeoUXP:D:T:f: !-pl: !-am !-ntp --batch-mode --quiet --offline --file: \
            --no-transfer-progress")],
    ),
    (
        &["bazel", "bazelisk", "buck", "buck2"],
        "",
        &[("build", "-c: --config:"), ("test", "-c: --config: --test_output:"), ("run", "-c: --config: >")],
    ),
    (&["mise"], "", &[("run", ">")]),
    (&["ninja"], "", &[("", "-C:f:j:k:vn")]),
    (
        &["cmake"],
        "",
        &[("", "-S:B:G:D:j=v --build: --target: --config: --parallel= --preset: --fresh --verbose")],
    ),
    (&["ctest"], "", &[("", "-VQj:R:E:L: --output-on-failure --test-dir: --parallel: --verbose --preset:")]),
    (&["meson"], "", &[("setup", ""), ("compile", "-C:"), ("test", "-C:v")]),
    (&["task"], "", &[("", "-psvf --force --silent --parallel --verbose")]),
    (&["tox"], "", &[("", "-e:qrvp=")]),
    (&["nox"], "", &[("", "-s:lrv")]),
    (
        &["pytest"],
        "",
        &[("", "-qvxsk:m:n:r: --maxfail: --tb: --cov= --cov-report: --lf --ff --durations: --verbose \
            --quiet --collect-only --junitxml: --timeout:")],
    ),
    (&["jest", "vitest"], "", &[("", "-iwt: --ci --run --coverage --watch --runInBand --silent --verbose --reporter:")]),
    (&["mocha", "ava", "rspec", "phpunit"], "", &[("", "")]),
    (
        &["playwright", "cypress"],
        "",
        &[("test", "-g: --grep: --project: --headed --reporter: --workers: --retries:"), ("run", ""), ("show-report", "")],
    ),
    (
        &["composer"],
        "",
        &[
            ("install", "0 -no --no-dev --no-interaction --prefer-dist --optimize-autoloader --no-scripts --no-progress"),
            ("run", ">"), ("run-script", ">"), ("test", ">"), ("dump-autoload", "-o"),
        ],
    ),
    (&["webpack"], "", &[("", "-w --mode: --watch --progress")]),
    (&["vite"], "", &[("build", "--mode: --outDir:"), ("dev", "--host= --port:"), ("preview", "--host= --port:"), ("", "0 --host= --port:")]),
    (&["rollup"], "", &[("", "-cw --watch")]),
    (&["turbo", "nx", "lerna"], "", &[("run", "--filter: --force --parallel --scope: >")]),
    (&["lefthook"], "", &[("run", "")]),
    (&["pre-commit"], "", &[("run", "-av --all-files --files --hook-stage: --from-ref: --to-ref:")]),
    (&["earthly"], "", &[("", "--ci")]),
    (&["act"], "", &[("", "-lj:")]),
    (&["vagrant"], "", &[("up", ""), ("validate", "")]),
    (&["packer"], "", &[("validate", "")]),
    (&["foreman", "overmind", "honcho"], "", &[("start", "-f:")]),
    // What these do is known, and none of it stays in the workspace, or it cannot be told.
    (&["husky", "tilt", "dagger", "cap", "fab"], "", &[]),
];

/// Programs that only read, count, tell or print what they are given, and commands of the shell. Their
/// words are looked at no further. A program that can write a file, start another or send something
/// with one of its options does not stand here.
pub const LEAVES: &[&str] = &[
    "echo",
    "printf",
    "print",
    "cat",
    "head",
    "tail",
    "grep",
    "egrep",
    "fgrep",
    "zgrep",
    "wc",
    "ls",
    "test",
    "[",
    "true",
    "false",
    ":",
    "sleep",
    "date",
    "cal",
    "expr",
    "seq",
    "yes",
    "tr",
    "cut",
    "paste",
    "join",
    "comm",
    "nl",
    "rev",
    "tac",
    "fold",
    "fmt",
    "column",
    "expand",
    "unexpand",
    "od",
    "hexdump",
    "strings",
    "cmp",
    "diff",
    "diff3",
    "cksum",
    "sum",
    "md5",
    "md5sum",
    "sha1sum",
    "sha256sum",
    "sha512sum",
    "shasum",
    "b2sum",
    "basename",
    "dirname",
    "realpath",
    "readlink",
    "pwd",
    "stat",
    "file",
    "du",
    "df",
    "id",
    "whoami",
    "groups",
    "who",
    "w",
    "uptime",
    "uname",
    "hostname",
    "arch",
    "nproc",
    "sw_vers",
    "getconf",
    "locale",
    "tty",
    "printenv",
    "env",
    "ps",
    "pgrep",
    "top",
    "free",
    "vm_stat",
    "vmstat",
    "iostat",
    "lsof",
    "netstat",
    "ss",
    "man",
    "apropos",
    "whatis",
    "which",
    "whereis",
    "type",
    "tput",
    "clear",
    "stty",
    "base64",
    "base32",
    "jq",
    "tree",
    "zcat",
    "xzcat",
    "bzcat",
    "bc",
    "factor",
    "numfmt",
    "shellcheck",
    "kill",
    "getent",
    "ping",
    "dig",
    "nslookup",
    "host",
    "mktemp",
    "sync",
    "iconv",
    "say",
    "banner",
    "figlet",
    // Commands of the shell.
    "cd",
    "pushd",
    "popd",
    "dirs",
    "set",
    "shift",
    "export",
    "local",
    "declare",
    "typeset",
    "readonly",
    "unset",
    "read",
    "mapfile",
    "readarray",
    "getopts",
    "let",
    "wait",
    "jobs",
    "fg",
    "bg",
    "disown",
    "trap",
    "eval",
    "source",
    ".",
    "exit",
    "return",
    "break",
    "continue",
    "exec",
    "umask",
    "ulimit",
    "times",
    "caller",
    "history",
    "shopt",
    "suspend",
    "logout",
    "help",
    "compgen",
    "complete",
    "compopt",
    "builtin",
    "command",
    "noglob",
    "nocorrect",
];

/// What a call of a listed program says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Said {
    pub operands: Vec<String>,
    /// Each option as it stands in the table, with its value.
    pub options: Vec<(String, Option<String>)>,
}

/// Whether an option is one of these, and whether it takes a value: always, or only one that is glued.
fn takes(options: Options, wanted: &str) -> Option<Take> {
    for token in options.split_whitespace() {
        let (names, take) = match (token.strip_suffix(':'), token.strip_suffix('=')) {
            (Some(names), _) => (names, Take::Value),
            (_, Some(names)) => (names, Take::Glued),
            _ => (token, Take::Nothing),
        };
        if let Some(long) = names.strip_prefix('!') {
            if long == wanted {
                return Some(take);
            }
        } else if names.starts_with("--") {
            if names == wanted {
                return Some(take);
            }
        } else if let (Some(letters), [b'-', letter]) = (token.strip_prefix('-'), wanted.as_bytes())
        {
            let mut all = letters.chars().peekable();
            while let Some(one) = all.next() {
                let own = match all.peek() {
                    Some(':') => Take::Value,
                    Some('=') => Take::Glued,
                    _ => Take::Nothing,
                };
                if own != Take::Nothing {
                    all.next();
                }
                if one == char::from(*letter) || one == '#' && letter.is_ascii_digit() {
                    return Some(own);
                }
            }
        }
    }
    let any = wanted.starts_with("--") && options.split_whitespace().any(|t| t == "--*");
    any.then_some(Take::Next)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Take {
    Nothing,
    Value,
    Glued,
    /// The next word, unless it is an option itself.
    Next,
}

/// Whether nothing is known of how a word begins, or of how many words it is: it may be an option.
fn may_be_option(word: &str) -> bool {
    word.starts_with([mark::ONE, mark::GLOB]) || word.contains(mark::MANY)
}

/// Read one option at the front of `words` and give back how many words it took. None: it is not known.
fn option(options: &[Options], words: &[String], said: &mut Said) -> Option<usize> {
    let word = words[0].as_str();
    let next = words.get(1);
    if word.contains([mark::MANY, mark::WORDS]) {
        return None;
    }
    let find = |name: &str| options.iter().find_map(|o| takes(o, name));
    let (name, glued) = match word.split_once('=') {
        Some((name, value)) => (name, Some(value.to_string())),
        None => (word, None),
    };
    if name.len() > 2 {
        if let Some(take) = find(name) {
            let own = glued.is_some();
            let value = match take {
                Take::Nothing if own => return None,
                Take::Value if !own => Some(next.filter(|v| !v.contains(mark::MANY))?.clone()),
                Take::Next if !own => next
                    .filter(|v| !v.starts_with('-') && !may_be_option(v))
                    .cloned(),
                _ => glued,
            };
            let more = usize::from(!own && value.is_some());
            said.options.push((name.into(), value));
            return Some(1 + more);
        }
    }
    if word.starts_with("--") {
        return None;
    }
    for (at, letter) in word.char_indices().skip(1) {
        let rest = &word[at + letter.len_utf8()..];
        let name = format!("-{letter}");
        match find(&name)? {
            Take::Value if rest.is_empty() => {
                let value = next.filter(|v| !v.contains(mark::MANY))?;
                said.options.push((name, Some(value.clone())));
                return Some(2);
            }
            Take::Value | Take::Glued => {
                said.options
                    .push((name, (!rest.is_empty()).then(|| rest.into())));
                return Some(1);
            }
            _ => said.options.push((name, None)),
        }
    }
    Some(1)
}

/// Whether a word is the one of a verb, whose `*` stands at its end. `*.*` is any name with a dot in it.
fn is(word: &str, wanted: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    if wanted == "*.*" {
        let named = word.starts_with(|c: char| c.is_ascii_alphabetic());
        return named && word.contains('.') && word.chars().all(plain);
    }
    match wanted.strip_suffix('*') {
        Some(start) => {
            word.starts_with(start) && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        }
        None => word == wanted,
    }
}

fn call(before: Options, verb: &str, own: Options, words: &[String]) -> Option<Said> {
    let (mut said, mut at) = (Said::default(), 0);
    for wanted in verb.split_whitespace() {
        loop {
            let word = words.get(at)?;
            if is(word, wanted) {
                at += 1;
                break;
            }
            if !word.starts_with('-') || word.len() < 2 {
                return None;
            }
            at += option(&[before], &words[at..], &mut said)?;
        }
    }
    let has = |token: &str| own.split_whitespace().any(|t| t == token);
    let both = [own, before];
    let options = if before.contains('^') {
        &both[..]
    } else {
        &both[..1]
    };
    while let Some(word) = words.get(at) {
        if word == "--" {
            said.operands.extend(words[at + 1..].iter().cloned());
            break;
        }
        if word.starts_with('-') && word.len() > 1 {
            at += option(options, &words[at..], &mut said)?;
            continue;
        }
        if may_be_option(word) {
            return None;
        }
        said.operands.push(word.clone());
        at += 1;
        if has(">") {
            said.operands.extend(words[at..].iter().cloned());
            return Some(said);
        }
    }
    let most = if has("0") { 0 } else { 1 };
    let few = !(has("0") || has("1")) || said.operands.len() <= most;
    few.then_some(said)
}

/// `tar xzf a` as `tar -x -z -f a`: the values of the letters stand behind them in their order.
fn old(words: &[String]) -> Vec<String> {
    let Some(first) = words
        .first()
        .filter(|w| !w.starts_with('-') && !w.is_empty())
    else {
        return words.to_vec();
    };
    let (mut all, mut rest) = (Vec::new(), words[1..].iter());
    for letter in first.chars() {
        all.push(format!("-{letter}"));
        if "fCbTX".contains(letter) {
            all.extend(rest.next().cloned());
        }
    }
    all.extend(rest.cloned());
    all
}

/// Whether a program has a row.
pub fn listed(name: &str) -> bool {
    GRAMMAR.iter().any(|row| row.0.contains(&name))
}

/// Whether a program has a row in [`OWN`].
pub fn owns(name: &str) -> bool {
    OWN.iter().any(|row| row.0.contains(&name))
}

/// `cargo +nightly test` is `cargo test` of another version.
fn bare<'a>(name: &str, words: &'a [String]) -> &'a [String] {
    let plain = |c: char| c.is_ascii_alphanumeric() || "+-._".contains(c);
    match words.split_first() {
        Some((first, rest))
            if name == "cargo" && first.starts_with('+') && first.chars().all(plain) =>
        {
            rest
        }
        _ => words,
    }
}

/// What of the workspace a call starts, by the verb of the table, and what it says. None: it is none
/// of [`OWN`], or it is not understood.
pub fn own(name: &str, words: &[String]) -> Option<(String, Said)> {
    let (_, before, verbs) = OWN.iter().find(|row| row.0.contains(&name))?;
    verbs.iter().find_map(|(verb, options)| {
        let said = call(before, verb, options, bare(name, words))?;
        Some((format!("{name} {verb}").trim_end().to_string(), said))
    })
}

/// What a call of a program in another language says before its file, with the options that its row
/// holds, and how many words that took.
pub fn asked(options: &'static str, words: &[String]) -> Option<(Said, usize)> {
    let (mut said, mut at) = (Said::default(), 0);
    while let Some(word) = words.get(at).filter(|w| w.starts_with('-') && w.len() > 1) {
        if word == "--" {
            at += 1;
            break;
        }
        at += option(&[options], &words[at..], &mut said)?;
    }
    Some((said, at.min(words.len())))
}

/// What a call of a listed program says, if every word of it is understood.
pub fn said(name: &str, words: &[String]) -> Option<Said> {
    if matches!(words, [one] if one == "--version" || one == "--help") {
        return Some(Said::default());
    }
    let (_, before, verbs) = GRAMMAR.iter().find(|row| row.0.contains(&name))?;
    let old = matches!(name, "tar" | "bsdtar").then(|| old(words));
    let words = bare(name, old.as_deref().unwrap_or(words));
    // The longest verb first, so that `stash` does not take what `stash drop` says.
    let mut verbs: Vec<_> = verbs.iter().collect();
    verbs.sort_by_key(|(verb, _)| std::cmp::Reverse(verb.len()));
    verbs
        .iter()
        .find_map(|(verb, own)| call(before, verb, own, words))
}

/// Programs of GNU that other systems name with a `g` before them.
const GNU: &[&str] = &[
    "make", "sed", "tar", "rm", "cp", "mv", "ln", "find", "xargs", "timeout", "install", "tee",
    "touch", "mkdir", "chmod", "chown", "chgrp", "truncate", "awk", "env", "nice", "nohup",
    "stdbuf", "unlink", "shred", "dd", "split", "csplit", "sort", "patch", "mktemp", "readlink",
    "realpath", "cat", "head", "tail", "date", "stat", "grep", "echo", "printf", "ls", "wc", "cut",
    "tr", "basename", "dirname",
];

/// The name under which a program is listed: without the number of its version, the `g` of GNU and the
/// ending of Windows. `known` says which names are.
pub fn program(name: &str, known: impl Fn(&str) -> bool) -> String {
    let name = name
        .strip_suffix(".exe")
        .or(name.strip_suffix(".cmd"))
        .unwrap_or(name);
    let bare = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    let bare = if bare == name {
        name
    } else {
        bare.trim_end_matches(['-', '_'])
    };
    for one in [name, bare] {
        if known(one) {
            return one.into();
        }
        if let Some(rest) = one.strip_prefix('g').filter(|r| GNU.contains(r)) {
            return rest.into();
        }
    }
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(text: &str) -> Option<Said> {
        let words: Vec<String> = text.split(' ').map(String::from).collect();
        said(&words[0], &words[1..])
    }

    #[test]
    fn a_call_is_understood_whole_or_not_at_all() {
        let some = |operands: &[&str], options: &[(&str, Option<&str>)]| {
            let options = options
                .iter()
                .map(|(n, v)| (n.to_string(), v.map(String::from)));
            let operands = operands.iter().map(|o| o.to_string()).collect();
            Some(Said {
                operands,
                options: options.collect(),
            })
        };
        for (text, wanted) in [
            ("git status", some(&[], &[])),
            (
                "git -C a log -5 --format=x b -- -c",
                some(
                    &["b", "-c"],
                    &[("-C", Some("a")), ("-5", None), ("--format", Some("x"))],
                ),
            ),
            (
                "git log -n5 -n 6 --since x",
                some(
                    &[],
                    &[("-n", Some("5")), ("-n", Some("6")), ("--since", Some("x"))],
                ),
            ),
            (
                "sed -Ei.bak p a",
                some(&["p", "a"], &[("-E", None), ("-i", Some(".bak"))]),
            ),
            ("cp a - -v", some(&["a", "-"], &[("-v", None)])),
            (
                "tar xzf a -C b c",
                some(
                    &["c"],
                    &[
                        ("-x", None),
                        ("-z", None),
                        ("-f", Some("a")),
                        ("-C", Some("b")),
                    ],
                ),
            ),
            (
                "docker run --rm a sh -c b",
                some(&["a", "sh", "-c", "b"], &[("--rm", None)]),
            ),
            (
                "aws ec2 describe-instances --a b --c --d=e",
                some(
                    &[],
                    &[("--a", Some("b")), ("--c", None), ("--d", Some("e"))],
                ),
            ),
            (
                "terraform -chdir=a fmt -check",
                some(&[], &[("-chdir", Some("a")), ("-check", None)]),
            ),
            (
                "kubectl get pods -n a",
                some(&["pods"], &[("-n", Some("a"))]),
            ),
            ("npm --version", some(&[], &[])),
            ("git stash drop", None),
            ("git status --porcelai", None),
            ("git status --short=x", None),
            ("git status -sX", None),
            ("git log -n", None),
            ("git log --since", None),
            ("git -x status", None),
            ("git frobnicate", None),
            ("git", None),
            ("git config --get a b", None),
            ("git remote rm a", None),
            ("npm version patch", None),
            ("aws s3api get-object x", None),
            ("aws x describe-a;b", None),
            ("ls -l", None),
        ] {
            assert_eq!(told(text), wanted, "{text}");
        }
        // What may be an option is one that is not known, unless `--` stands before it.
        for (mark, fine) in [
            (mark::ONE, false),
            (mark::MANY, false),
            (mark::GLOB, false),
            (mark::WORD, true),
            (mark::HOME, true),
        ] {
            assert_eq!(told(&format!("cp {mark} b")).is_some(), fine);
            assert!(told(&format!("cp -- {mark} b")).is_some());
        }
        for text in ["cp -t \u{E003}", "git log --since \u{E003}", "cp -\u{E003}"] {
            assert_eq!(told(text), None, "{text}");
        }
    }

    #[test]
    fn a_program_has_one_name() {
        let known = |n: &str| ["pip", "python", "make", "bzip2", "git"].contains(&n);
        for (name, wanted) in [
            ("pip3.11", "pip"),
            ("python3", "python"),
            ("pip-3.9", "pip"),
            ("gmake", "make"),
            ("grm", "rm"),
            ("bzip2", "bzip2"),
            ("git", "git"),
            ("git.exe", "git"),
            ("gcc", "gcc"),
            ("x264", "x264"),
            ("make4", "make"),
        ] {
            assert_eq!(program(name, known), wanted);
        }
    }

    /// The table is read by a small language of its own, so a slip in it would open a door.
    #[test]
    fn the_table_says_what_it_seems_to() {
        let mut names = std::collections::HashSet::new();
        for (programs, before, verbs) in GRAMMAR {
            for name in *programs {
                assert!(names.insert(name), "{name} has two rows");
                assert!(!LEAVES.contains(name), "{name}");
            }
            for options in verbs.iter().map(|(_, own)| own).chain([before]) {
                for token in options.split_whitespace() {
                    let mark = ["0", "1", ">", "^", "--*"].contains(&token);
                    let word = token.starts_with('-') || token.starts_with("!-");
                    assert!(mark || word, "{programs:?}: {token}");
                }
            }
        }
    }
}
