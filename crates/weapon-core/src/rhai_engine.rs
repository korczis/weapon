//! Rhai is weapon's extensibility layer: pipelines that compose capabilities.
//!
//! Scripts get a small, safe API:
//!   * `list()`            -> array of capability ids
//!   * `count()`           -> number of capabilities
//!   * `invoke(id)`        -> JSON string of the run result
//!   * `invoke(id, args)`  -> same, with extra string arguments
//!   * `sh(command)`       -> JSON string (exec mode only, otherwise throws)
//!   * `log(message)`      -> record a line in the audit log
//!
//! A fresh engine is built per run; the registry is shared read-only.

use std::sync::Arc;

use rhai::{Array, Engine, EvalAltResult};
use serde_json::json;

use crate::audit::Audit;
use crate::capability::execute_raw;
use crate::config::Config;
use crate::registry::Registry;

/// Run a Rhai pipeline. Blocking; call from a blocking context.
pub fn run_script(
    cfg: &Config,
    reg: Arc<Registry>,
    audit: Audit,
    script: &str,
    caller: &str,
) -> anyhow::Result<String> {
    let mut engine = Engine::new();
    engine.set_max_expr_depths(128, 128);

    let reg_list = reg.clone();
    engine.register_fn("list", move || -> Array {
        reg_list.all().iter().map(|c| c.id.clone().into()).collect()
    });

    let reg_count = reg.clone();
    engine.register_fn("count", move || -> i64 { reg_count.len() as i64 });

    let reg_inv = reg.clone();
    let orchestrate = cfg.modes.orchestrate;
    let audit_inv = audit.clone();
    let caller_inv = caller.to_string();
    engine.register_fn(
        "invoke",
        move |id: &str| -> Result<String, Box<EvalAltResult>> {
            invoke_impl(&reg_inv, orchestrate, &audit_inv, &caller_inv, id, &[])
        },
    );

    let reg_inv2 = reg.clone();
    let audit_inv2 = audit.clone();
    let caller_inv2 = caller.to_string();
    engine.register_fn(
        "invoke",
        move |id: &str, args: Array| -> Result<String, Box<EvalAltResult>> {
            let extra: Vec<String> = args.into_iter().map(|d| d.to_string()).collect();
            invoke_impl(
                &reg_inv2,
                orchestrate,
                &audit_inv2,
                &caller_inv2,
                id,
                &extra,
            )
        },
    );

    let exec_allowed = cfg.exec_allowed();
    let exec_root = cfg.root.clone();
    let audit_sh = audit.clone();
    let caller_sh = caller.to_string();
    engine.register_fn(
        "sh",
        move |command: &str| -> Result<String, Box<EvalAltResult>> {
            if !exec_allowed {
                return Err("exec mode is disabled (set modes.exec and an exec token)".into());
            }
            audit_sh.record("rhai.sh", &caller_sh, json!({ "command": command }));
            let r = execute_raw(command, &exec_root).map_err(|e| e.to_string())?;
            Ok(result_json(&r))
        },
    );

    let audit_log = audit.clone();
    let caller_log = caller.to_string();
    engine.register_fn("log", move |message: &str| {
        audit_log.record("rhai.log", &caller_log, json!({ "message": message }));
    });

    let value = engine
        .eval::<rhai::Dynamic>(script)
        .map_err(|e| anyhow::anyhow!("rhai error: {e}"))?;
    Ok(value.to_string())
}

fn invoke_impl(
    reg: &Registry,
    orchestrate: bool,
    audit: &Audit,
    caller: &str,
    id: &str,
    extra: &[String],
) -> Result<String, Box<EvalAltResult>> {
    if !orchestrate {
        return Err("orchestrate mode is disabled".into());
    }
    audit.record("rhai.invoke", caller, json!({ "id": id, "args": extra }));
    let r = reg.invoke(id, extra).map_err(|e| e.to_string())?;
    Ok(result_json(&r))
}

fn result_json(r: &crate::capability::InvokeResult) -> String {
    json!(r).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{Capability, CapabilityKind, Danger, Invocation};
    use std::path::PathBuf;

    fn echo_registry() -> Arc<Registry> {
        Arc::new(Registry::new(vec![Capability {
            id: "echo".into(),
            kind: CapabilityKind::Script,
            name: "echo".into(),
            description: "echo".into(),
            source: PathBuf::from("/x"),
            module: None,
            tags: vec![],
            danger: Danger::Low,
            invocation: Some(Invocation {
                program: "/bin/echo".into(),
                args: vec!["hi".into()],
                cwd: std::env::temp_dir(),
            }),
        }]))
    }

    fn audit() -> Audit {
        Audit::new(std::env::temp_dir().join(format!("weapon-rhai-{}.jsonl", std::process::id())))
    }

    #[test]
    fn count_and_list_work() {
        let cfg = Config::default();
        let out = run_script(&cfg, echo_registry(), audit(), "count()", "test").unwrap();
        assert_eq!(out, "1");
    }

    #[test]
    fn invoke_runs_capability() {
        let cfg = Config::default();
        let out = run_script(&cfg, echo_registry(), audit(), r#"invoke("echo")"#, "test").unwrap();
        assert!(out.contains("\"stdout\""));
        assert!(out.contains("hi"));
    }

    #[test]
    fn sh_blocked_without_exec() {
        let cfg = Config::default(); // exec off
        let err = run_script(&cfg, echo_registry(), audit(), r#"sh("echo x")"#, "test");
        assert!(err.is_err(), "sh must be blocked when exec is off");
    }

    #[test]
    fn sh_runs_with_exec() {
        let mut cfg = Config::default();
        cfg.modes.exec = true;
        cfg.exec_token = "t".into();
        let out = run_script(&cfg, echo_registry(), audit(), r#"sh("printf ok")"#, "test").unwrap();
        assert!(out.contains("ok"));
    }

    #[test]
    fn list_log_and_invoke_with_arguments() {
        let script = r#"log("note"); list()[0] + invoke("echo", ["there"])"#;
        let out = run_script(&Config::default(), echo_registry(), audit(), script, "test").unwrap();
        assert!(out.starts_with("echo{"), "got: {out}");
        assert!(out.contains("hi there"), "got: {out}");
    }

    #[test]
    fn invoke_is_refused_when_orchestration_is_off() {
        let mut cfg = Config::default();
        cfg.modes.orchestrate = false;
        let err = run_script(&cfg, echo_registry(), audit(), r#"invoke("echo")"#, "test")
            .unwrap_err()
            .to_string();
        assert!(err.contains("orchestrate mode is disabled"), "got: {err}");
    }

    #[test]
    fn a_failed_run_is_an_error_of_the_script() {
        let mut cfg = Config::default();
        cfg.modes.exec = true;
        cfg.exec_token = "t".into();
        cfg.root = PathBuf::from("/does/not/exist");
        for script in [r#"sh("true")"#, r#"invoke("nope")"#] {
            assert!(run_script(&cfg, echo_registry(), audit(), script, "test").is_err());
        }
    }
}
