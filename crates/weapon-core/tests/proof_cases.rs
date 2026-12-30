//! The exec gate answers the cases that `lean/Check.lean` puts to its model.

use weapon_core::Config;

#[test]
fn the_exec_gate_answers_as_its_model() {
    let all = include_str!("../../../tests/proof-cases.json");
    let all: serde_json::Value = serde_json::from_str(all).unwrap();
    for case in all["exec"].as_array().unwrap() {
        let mut cfg = Config::default();
        cfg.modes.exec = case["in"]["on"].as_bool().unwrap();
        cfg.exec_token = case["in"]["token"].as_str().unwrap().into();
        assert_eq!(case["out"], cfg.exec_allowed(), "{case}");
    }
}
