// Run the first script capability and read its answer.
let scripts = list().filter(|id| id.ends_with("-sh"));

if scripts.is_empty() {
    print("This workspace has no shell script");
} else {
    let answer = parse_json(invoke(scripts[0]));
    print(`exit ${answer.exit} after ${answer.duration_ms} ms`);
    print(answer.stdout);
}
