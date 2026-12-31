//! A real library, built here, that leaves a mark when it is opened: a list never opens it.

use std::path::{Path, PathBuf};
use std::process::Command;

use weapon_core::config::Modes;
use weapon_core::registry::Call;
use weapon_core::request::Invoke;
use weapon_core::{Config, Registry};

const SOURCE: &str = r###"
#[no_mangle]
pub extern "C" fn weapon_plugin_abi_version() -> u32 {
    std::fs::write(env!("MARK"), "opened").unwrap();
    ABI
}
#[no_mangle]
pub extern "C" fn weapon_plugin_manifest() -> *const std::os::raw::c_char {
    concat!(r##"{"name":"p","capabilities":[{"id":"say","name":"say","program":"echo","args":["said"]}]}"##, "\0").as_ptr().cast()
}
"###;

fn build(dir: &Path, name: &str, abi: u32) -> PathBuf {
    let source = dir.join(format!("{name}.rs"));
    std::fs::write(&source, SOURCE.replace("ABI\n", &format!("{abi}\n"))).unwrap();
    let library = dir.join("plugins").join(format!("{name}.so"));
    let built = Command::new("rustc")
        .args(["--crate-type", "cdylib", "-o"])
        .args([&library, &source])
        .env("MARK", dir.join("opened"))
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    library
}

#[test]
fn a_library_is_opened_by_a_call_in_elevated_mode_and_by_nothing_else() {
    let dir = std::env::temp_dir().join(format!("weapon-native-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("plugins")).unwrap();
    std::fs::create_dir_all(dir.join("tree")).unwrap();
    let library = build(&dir, "p", 1);
    let cfg = Config {
        root: dir.join("tree"),
        plugins_dir: dir.join("plugins"),
        ..Config::default()
    };
    let opened = || std::fs::remove_file(dir.join("opened")).is_ok();
    let call = |elevated: bool, id: &str| {
        let modes = Modes {
            elevated,
            ..Modes::default()
        };
        let id = id.to_string();
        let asked = Invoke {
            id,
            ..Invoke::default()
        };
        let reg = Registry::discover(&cfg);
        assert!(!opened(), "a list opened the library");
        match reg.judge(&modes, &asked, None)? {
            Call::Program(program) => program.run(&Default::default()).map_err(|e| e.to_string()),
            Call::Script(_) => unreachable!("a plugin is no script"),
        }
    };

    // Without a description the only thing to call is the question for one.
    let ask = "plugin-p-so-describe";
    assert!(call(false, ask).unwrap_err().contains("elevated mode"));
    assert!(!opened());
    let description = call(true, ask).unwrap().stdout;
    assert!(opened());

    let beside = library.with_extension("so.json");
    std::fs::write(&beside, &description).unwrap();
    assert!(call(false, "plugin-p-say")
        .unwrap_err()
        .contains("elevated mode"));
    assert!(!opened());
    assert_eq!(call(true, "plugin-p-say").unwrap().stdout, "said\n");
    assert!(opened());

    // The file lies about what the library offers.
    std::fs::write(&beside, description.replace("said", "other")).unwrap();
    let why = call(true, "plugin-p-say").unwrap_err();
    assert!(why.contains("tells another description"), "{why}");

    build(&dir, "old", 7);
    opened();
    let why = call(true, "plugin-old-so-describe").unwrap_err();
    assert!(why.contains("reports ABI 7"), "{why}");
    std::fs::remove_dir_all(&dir).unwrap();
}
