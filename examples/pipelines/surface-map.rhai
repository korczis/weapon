// Group the capabilities by a word in their name. Reads only.
let words = ["build", "test", "deploy", "serve", "db"];
let map = #{};

for id in list() {
    for word in words {
        if id.contains(word) {
            map[word] = (map[word] ?? 0) + 1;
        }
    }
}

for word in map.keys() {
    print(`${word}: ${map[word]}`);
}
map
