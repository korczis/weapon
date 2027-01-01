//! What a case costs as it grows: reading its journal, one more statement, and the report.

use criterion::{criterion_group, criterion_main, Criterion};
use serde_json::json;
use weapon_cases::acquisition::{Acquisition, Given, Kind};
use weapon_cases::image::Agrees;
use weapon_cases::intake::Folder;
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
    large(c, &cases, &id, &root);
    let _ = std::fs::remove_dir_all(root);
}

/// A file goes into a case and out of it, and is hashed on the way.
fn large(c: &mut Criterion, cases: &Cases, id: &str, root: &std::path::Path) {
    let intake = root.join("intake");
    std::fs::create_dir_all(&intake).unwrap();
    std::fs::write(intake.join("disk.raw"), vec![7; 8 << 20]).unwrap();
    let folder = Folder::open(&intake).unwrap();
    let record = |segments| Acquisition {
        form: weapon_cases::acquisition::FORM.into(),
        given: Given {
            kind: Kind::HandedOver,
            by: "bench".into(),
            facts: Default::default(),
            reference: None,
        },
        untold: Vec::new(),
        segments,
        missing: Vec::new(),
        vouched_from: String::new(),
        compared: Agrees::NotGiven,
    };
    let take = || {
        let files = [folder.file("disk.raw").unwrap()];
        let from = ("bench", None);
        cases
            .take(id, &files, from, record, "bench", &|| false)
            .unwrap()
    };
    c.bench_function("artifact_take_8_mib", |b| b.iter(take));
    let of = take().record.segments[0].artifact.clone();
    let (case, to) = (cases.read(id).unwrap(), root.join("copy"));
    c.bench_function("artifact_copy_8_mib", |b| {
        b.iter(|| {
            cases.copy(&case, &of, &to, &|| false).unwrap();
            std::fs::remove_file(&to).unwrap();
        })
    });
}

criterion_group!(benches, bench);
criterion_main!(benches);
