//! The topics behind the tiles: what is derived, what is refused, and the real ones.

use serde_json::{json, Value};
use std::path::Path;
use weapon_site::suites::Evidence;
use weapon_site::{model, topics};

const WORKS: &str = "[book]\nby = \"A\"\nwork = \"B\"\nhref = \"https://example.org/\"\n\
                     [other]\nby = \"C\"\nwork = \"D\"\nhref = \"https://example.org/d\"";

fn topic(en: &str, cs: &str) -> String {
    format!(
        "sources = [\"a.rs\"]\ntitle = {{ en = \"One\", cs = \"Jedna\" }}\n\
         about = {{ en = \"On one\", cs = \"O jedné\" }}\n\
         abstract = {{ en = \"Short [@book].\", cs = \"Krátce [@book].\" }}\n\
         [[sections]]\nid = \"s\"\ntitle = {{ en = \"First\", cs = \"První\" }}\n\
         text = {{ en = \"{en}\", cs = \"{cs}\" }}"
    )
}

fn files(list: &[(&str, String)]) -> Vec<(String, String)> {
    let own = |(id, text): &(&str, String)| (id.to_string(), text.clone());
    list.iter().map(own).collect()
}

fn pair() -> Vec<(String, String)> {
    let first = topic(
        "See [two](topic:two), [@other] and [@book].",
        "Viz [@other], [@book] a [dvě](topic:two).",
    );
    let second = topic("Read [the code](src:b.rs).", "Čtěte [kód](src:b.rs).");
    files(&[("one", first), ("two", second)])
}

fn tiles(ids: &[&str]) -> Value {
    let tiles: Vec<Value> = ids.iter().map(|id| json!({ "topic": id })).collect();
    json!({ "papers": { "groups": [{ "tiles": tiles }] } })
}

#[test]
fn marks_become_links_numbers_and_ways_back() {
    let topics = topics::load(WORKS, &pair()).unwrap();
    let order = topics.order(&tiles(&["two", "one", "two"])).unwrap();
    assert_eq!(order, ["two", "one"]);
    let told = topics.told(1, &order, &Evidence::default(), "abc", |path| {
        format!("/x/cs/{path}")
    });
    let one = &told[1];
    assert_eq!(one["url"], "/x/cs/topics/one/");
    let text = one["sections"][0]["text"].as_str().unwrap();
    assert_eq!(
        text,
        "Viz [\\[2\\]](#ref-2), [\\[1\\]](#ref-1) a [dvě](/x/cs/topics/two/)."
    );
    assert_eq!(one["refs"][1]["work"], "D");
    assert_eq!(one["sources"][0]["path"], "a.rs");
    assert_eq!(one["minutes"], 1);
    assert_eq!(one["lab"], "");
    assert_eq!(one["cited_by"], json!([]));
    let two = &told[0];
    assert_eq!(two["cited_by"][0]["title"], "Jedna");
    let text = two["sections"][0]["text"].as_str().unwrap();
    assert!(text.contains("](https://github.com/korczis/weapon/blob/abc/b.rs)"));
    assert!(topics.sources().contains(&"b.rs".to_string()));
    // A work is kept as long as a topic or a use case cites it.
    let more =
        format!("{WORKS}\n[lost]\nby = \"L\"\nwork = \"L\"\nhref = \"https://example.org/l\"");
    let topics = topics::load(&more, &pair()).unwrap();
    assert!(topics
        .unused(&[])
        .contains(&"references.toml: nothing cites lost".to_string()));
    assert!(!topics
        .unused(&["lost".into()])
        .iter()
        .any(|f| f.contains("lost")));
}

#[test]
fn a_topic_that_is_not_whole_is_refused() {
    let refused = |list: &[(&str, String)]| topics::load(WORKS, &files(list)).unwrap_err();
    let said = refused(&[(
        "one",
        topic("[@none] [x](topic:one)", "[@none] [y](topic:one)"),
    )]);
    for why in ["one: none is no known work", "one: one is no known work"] {
        assert!(said.contains(why), "{said}");
    }
    let said = refused(&[("one", topic("a [@other]", "b"))]);
    assert!(said.contains("the languages cite or link different things"));
    let said = refused(&[("one", "title = { en = \"T\", cs = \"N\" }".into())]);
    assert!(said.contains("one: no abstract") && said.contains("one: no sources"));
    let said = refused(&[("one", "title = \"T\"".into())]);
    assert!(said.contains("a text needs"));
    assert!(topics::load("[a]\nx = \"y\"", &[]).is_err());
}

#[test]
fn a_tile_without_a_topic_and_a_topic_without_a_tile_are_refused() {
    let topics = topics::load(WORKS, &pair()).unwrap();
    let said = topics.order(&tiles(&["one", "three"])).unwrap_err();
    assert!(said.contains("/papers/groups/1: the tile leads to no topic `three`"));
    assert!(said.contains("topics/two.toml: no tile leads to it"));
    let said = topics.order(&json!({ "surfaces": { "tabs": [{}] } }));
    assert!(said.unwrap_err().contains("no topic ``"));
}

#[test]
fn every_file_the_site_names_is_in_the_repository() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |path: &Path| std::fs::read_to_string(path).unwrap();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(root.join("site/i18n/topics")).unwrap() {
        let path = entry.unwrap().path();
        let id = path.file_stem().unwrap().to_string_lossy().into_owned();
        files.push((id, read(&path)));
    }
    let topics = topics::load(&read(&root.join("site/i18n/references.toml")), &files).unwrap();
    // The words of the operations and routes are whole only with the code's English (model.rs).
    let mut words: toml::Table = read(&root.join("site/i18n/site.toml")).parse().unwrap();
    words.retain(|name, _| name != "labs" && name != "api");
    let words = model::load(&words.to_string()).unwrap();
    assert_eq!(topics.order(&words.by_lang[0]).unwrap().len(), files.len());
    let gone: Vec<String> = topics
        .sources()
        .into_iter()
        .filter(|path| !root.join(path).is_file())
        .collect();
    assert_eq!(gone, Vec::<String>::new());
}
