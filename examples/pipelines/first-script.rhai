// Run one script of the workspace and read its answer. Name it here; until then this only lists them.
let wanted = "";

if wanted == "" {
    let scripts = list().filter(|id| id.ends_with("-sh"));
    print(`shell scripts: ${scripts.len()}; put the id of one into wanted to run it`);
    for id in scripts { print(id); }
    return ();
}
let answer = parse_json(invoke(wanted));
print(`exit ${answer.exit} after ${answer.duration_ms} ms`);
print(answer.stdout);
answer.exit
