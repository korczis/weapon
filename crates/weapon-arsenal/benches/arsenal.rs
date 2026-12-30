//! Benchmarks of what the arsenal adds to a run: cutting a target up and reading nmap's output.

use criterion::{criterion_group, criterion_main, Criterion};
use weapon_arsenal::target::{blocks, without};
use weapon_arsenal::Parser;
use weapon_core::Ipv4Range;

fn bench_exclusions(c: &mut Criterion) {
    let range = |text: &str| Ipv4Range::parse(text).unwrap();
    let holes: Vec<_> = (0..100).map(|i| range(&format!("198.18.{i}.9"))).collect();
    c.bench_function("cut_100_addresses_out_of_a_slash_15", |b| {
        b.iter(|| {
            without(&[range("198.18.0.0/15")], &holes)
                .iter()
                .flat_map(blocks)
                .count()
        })
    });
}

fn bench_nmap(c: &mut Criterion) {
    let port = |p: u32| {
        format!(
            r#"<port protocol="tcp" portid="{p}"><state state="open"/><service name="s"/></port>"#
        )
    };
    let lines: Vec<String> = (1..=1000).map(port).collect();
    c.bench_function("read_1000_open_ports", |b| {
        b.iter(|| {
            let mut parser = Parser::new("nmap");
            parser.push(r#"<address addr="192.0.2.1"/>"#);
            let found = lines.iter().map(|l| parser.push(l).len()).sum::<usize>();
            assert_eq!(found, 1000);
        })
    });
}

criterion_group!(benches, bench_exclusions, bench_nmap);
criterion_main!(benches);
