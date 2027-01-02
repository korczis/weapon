//! Benchmarks of what the arsenal adds to a run: cutting a target up and reading nmap's output.

use criterion::{criterion_group, criterion_main, Criterion};
use weapon_arsenal::target::{blocks, without};
use weapon_arsenal::{clear, Asked, Parser};
use weapon_core::audit::Audit;
use weapon_core::{Config, Ipv4Range};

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

/// What weapon does around a passive program: judge the question and read 1000 lines of its answer. The program
/// is an empty file that nobody starts, and its lines are ready.
fn bench_lookup(c: &mut Criterion) {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("weapon-bench-lookup-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let program = dir.join("subfinder");
    std::fs::write(&program, "").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let cfg = Config {
        audit_log: dir.join("audit.jsonl"),
        ..Config::default()
    };
    let asked = Asked {
        tool: "subfinder".into(),
        target: "example.com".into(),
        limits: None,
        given: None,
    };
    let lines: Vec<String> = (0..1000).map(|n| format!("h{n}.example.com")).collect();
    c.bench_function("operation_lookup_1000_lines", |b| {
        b.iter(|| {
            let vars = [("PATH".into(), dir.clone().into_os_string())];
            let audit = Audit::new(&cfg.audit_log);
            clear(&cfg, audit, "bench", &asked, chrono::Utc::now(), vars).unwrap();
            let mut parser = Parser::new("subfinder");
            let found = lines.iter().map(|l| parser.push(l).len()).sum::<usize>();
            assert_eq!(found, 1000);
        })
    });
    std::fs::remove_dir_all(dir).unwrap();
}

criterion_group!(benches, bench_exclusions, bench_nmap, bench_lookup);
criterion_main!(benches);
