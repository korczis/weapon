//! Benchmarks for the hot paths: slug generation, discovery over a synthetic
//! tree, and registry filtering.

use std::fs;
use std::path::PathBuf;

use criterion::{criterion_group, criterion_main, Criterion};
use weapon_core::capability::slug;
use weapon_core::registry::Filter;
use weapon_core::{Config, Registry};

fn synthetic_tree(crates: usize) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("weapon-bench-{}-{crates}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for i in 0..crates {
        let c = dir.join(format!("crate{i}/src"));
        fs::create_dir_all(&c).unwrap();
        fs::write(
            c.parent().unwrap().join("justfile"),
            "build:\n\techo b\ntest:\n\techo t\n",
        )
        .unwrap();
        fs::write(
            c.parent().unwrap().join("Cargo.toml"),
            format!("[package]\nname = \"crate{i}\"\nversion = \"0.1.0\"\n"),
        )
        .unwrap();
        fs::write(c.join("main.rs"), "fn main() {}\n").unwrap();
    }
    dir
}

fn bench_slug(c: &mut Criterion) {
    c.bench_function("slug", |b| {
        b.iter(|| slug(&["module", "Some Label", "just", "a-recipe-Name"]))
    });
}

fn bench_discover(c: &mut Criterion) {
    let root = synthetic_tree(50);
    let cfg = Config {
        root: root.clone(),
        max_depth: 4,
        ..Config::default()
    };
    c.bench_function("discover_50_crates", |b| {
        b.iter(|| Registry::discover(&cfg).len())
    });
    let _ = fs::remove_dir_all(&root);
}

fn bench_filter(c: &mut Criterion) {
    let root = synthetic_tree(50);
    let cfg = Config {
        root: root.clone(),
        max_depth: 4,
        ..Config::default()
    };
    let reg = Registry::discover(&cfg);
    c.bench_function("filter_query", |b| {
        b.iter(|| {
            reg.list(&Filter {
                query: Some("build".into()),
                ..Default::default()
            })
            .len()
        })
    });
    let _ = fs::remove_dir_all(&root);
}

criterion_group!(benches, bench_slug, bench_discover, bench_filter);
criterion_main!(benches);
