//! What a case costs as it grows: reading its journal, one more statement, and the report.

use criterion::{criterion_group, criterion_main, Criterion};
use serde_json::json;
use weapon_cases::report::Language;
use weapon_cases::Cases;

fn grown(items: usize) -> (Cases, String, std::path::PathBuf) {
    let root =
        std::env::temp_dir().join(format!("weapon-cases-bench-{items}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let cases = Cases::new(&root);
    let opened = json!({ "title": "t", "question": "q", "client": "c", "synthetic": true });
    let id = cases
        .open(serde_json::from_value(opened).unwrap(), "bench")
        .unwrap()
        .id;
    let text: String = (1..=items)
        .map(|n| format!("line {n} of the constructed text\n"))
        .collect();
    let one = json!({ "name": "text", "media": "text/plain", "source": "bench" });
    cases
        .add(
            &id,
            serde_json::from_value(one).unwrap(),
            text.as_bytes(),
            "bench",
        )
        .unwrap();
    for n in 1..=items {
        let claim = json!({ "kind": "claim", "text": "It is so", "facts": { "standing": "source" },
            "supports": [format!("a1#L{n}")], "by": "bench" });
        cases
            .say(&id, serde_json::from_value(claim).unwrap(), "bench")
            .unwrap();
    }
    (cases, id, root)
}

fn bench(c: &mut Criterion) {
    let (cases, id, root) = grown(200);
    let case = cases.read(&id).unwrap();
    c.bench_function("case_read_200", |b| b.iter(|| cases.read(&id).unwrap()));
    c.bench_function("case_report_200", |b| {
        b.iter(|| cases.report(&case, Language::En).unwrap())
    });
    let folder = cases.export(&case, &Default::default()).unwrap();
    c.bench_function("export_verify_200", |b| {
        b.iter(|| weapon_verify::verify(&folder, &weapon_verify::Reference::default()))
    });
    let _ = std::fs::remove_dir_all(root);
}

criterion_group!(benches, bench);
criterion_main!(benches);
