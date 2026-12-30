//! What a program gets from the environment of weapon: almost nothing.
//!
//! A program reads more than its command line. `NMAP_ARGS` adds targets and options to nmap, and
//! a configuration file in the home folder can do the same to others. So only a few variables
//! pass, and the program is found by weapon and not by whatever `PATH` means later.

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// The variables that pass. `PATH` passes without its relative entries.
const PASS: [&str; 3] = ["PATH", "LANG", "TMPDIR"];

/// The environment of a program, without the folder it gets as its home.
pub fn passed(vars: impl IntoIterator<Item = (OsString, OsString)>) -> Vec<(String, String)> {
    let known = |name: &str| PASS.contains(&name) || name.starts_with("LC_");
    let text = |(name, value): (OsString, OsString)| {
        Some((name.into_string().ok()?, value.into_string().ok()?))
    };
    let all = vars.into_iter().filter_map(text);
    let kept = all.filter(|(name, _)| known(name));
    kept.map(|(name, value)| match &*name {
        "PATH" => (name, absolute(&value)),
        // The program does not work in the folder weapon was started in.
        "TMPDIR" => (name, whole(value)),
        _ => (name, value),
    })
    .collect()
}

/// An empty or relative entry means the folder weapon was started in, which may be anybody's.
fn absolute(path: &str) -> String {
    let entries: Vec<_> = path.split(':').filter(|e| e.starts_with('/')).collect();
    entries.join(":")
}

fn whole(path: String) -> String {
    let whole = std::path::absolute(&path);
    whole.map_or(path, |whole| whole.display().to_string())
}

/// The program `PATH` finds under this name, in an absolute folder only.
pub fn find(program: &str, env: &[(String, String)]) -> Result<String, String> {
    let path = env.iter().find(|(name, _)| name == "PATH");
    let entries = path.map_or("", |(_, value)| value).split(':');
    let entries = entries.filter(|e| e.starts_with('/'));
    for file in entries.map(|e| Path::new(e).join(program)) {
        let Ok(about) = std::fs::metadata(&file) else {
            continue;
        };
        let mode = about.permissions().mode();
        if !about.is_file() || mode & 0o111 == 0 {
            continue;
        }
        let file = file.display();
        if mode & 0o6000 != 0 {
            return Err(format!(
                "{file} runs as another user, so weapon could not stop it"
            ));
        }
        return Ok(file.to_string());
    }
    Err(format!(
        "`{program}` is in no absolute folder of PATH; install it, or add its folder to PATH"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn little_passes() {
        let vars = [
            ("PATH", "/a:.::b:/c"),
            ("LC_ALL", "C"),
            ("NMAP_ARGS", "-sV"),
            ("HOME", "/me"),
        ];
        let odd = (OsString::from("LANG"), OsString::from_vec(vec![0xff]));
        let all = vars.map(|(n, v)| (n.into(), v.into())).into_iter();
        let wanted = [("PATH", "/a:/c"), ("LC_ALL", "C")];
        assert_eq!(
            passed(all.chain([odd])),
            wanted.map(|(n, v)| (n.to_string(), v.to_string()))
        );
    }

    #[test]
    fn a_program_is_found_as_itself() {
        let dir = std::env::temp_dir().join(format!("weapon-find-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub/tool")).unwrap();
        let path = format!("{0}/none:{0}/sub:{0}", dir.display());
        let env = [("PATH".to_string(), path)];
        let file = dir.join("tool");
        std::fs::write(&file, "").unwrap();
        for (mode, wanted) in [
            (0o644, "in no absolute folder"),
            (0o4755, "as another user"),
            (0o755, ""),
        ] {
            let mode = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(&file, mode).unwrap();
            match find("tool", &env) {
                Ok(found) => assert_eq!((found, wanted), (file.display().to_string(), "")),
                Err(why) => assert!(!wanted.is_empty() && why.contains(wanted), "{why}"),
            }
        }
        // An empty entry is the folder this test runs in, and there this name is a program.
        let here = "../../scripts/docs.sh";
        assert!(Path::new(here).is_file());
        for path in ["", ".", "src:"] {
            let env = [("PATH".to_string(), path.to_string())];
            assert!(find(here, &env).is_err(), "{path}");
        }
        assert!(find(here, &[]).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
