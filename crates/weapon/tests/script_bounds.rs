//! Scripts that once ended weapon itself, by its stack or its memory. Each runs in a process of its own
//! with a time limit, because one that is not refused takes that process with it.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn a_function_of_rhai_puts_no_function_into_a_map() {
    let dir = std::env::temp_dir().join(format!("weapon-bounds-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bounds = "[script]\nseconds = 5\nmemory_mib = 50\n";
    let config = format!("audit_log = \"audit.jsonl\"\n{bounds}");
    std::fs::write(dir.join("weapon.toml"), config).unwrap();
    // One that holds itself, a chain that ends the stack when it is dropped, and one that doubles each round.
    let itself = r#"m.zip("k", |x| g); g = [m.k]; #{ a: g }.to_json()"#;
    let chain =
        r#"for i in 0..3000000 { let p = g; m.zip("k", |x| p); g = [m.k]; } g = 0; m = 0; 1"#;
    let doubles = r#"for i in 0..40 { let p = g; let q = g; m.zip("k", |x| [p, q]); g = [m.k]; }
        #{ a: g }.to_json().len()"#;
    for body in [itself, chain, doubles] {
        for (head, why) in [
            (r#"let m = #{ zip: Fn("set") };"#, "`Fn` is refused"),
            (
                "fn set(a) { a } let m = #{ zip: set };",
                "`set` is no variable",
            ),
        ] {
            let script = dir.join("script.rhai");
            std::fs::write(&script, format!("{head} let g = 0; {body}")).unwrap();
            let mut weapon = Command::new(env!("CARGO_BIN_EXE_weapon"));
            weapon.arg("--config").arg(dir.join("weapon.toml"));
            weapon.arg("--root").arg(&dir).arg("rhai").arg(script);
            let mut child = weapon.stderr(Stdio::piped()).spawn().unwrap();
            let began = Instant::now();
            while child.try_wait().unwrap().is_none() {
                if began.elapsed() > Duration::from_secs(20) {
                    child.kill().unwrap();
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let mut told = String::new();
            child.stderr.unwrap().read_to_string(&mut told).unwrap();
            assert!(told.contains(why), "{head} {body}: {told}");
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
