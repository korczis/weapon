//! The weapon website, in Czech and English.
//!
//! `data` projects the discovered capabilities and the words of `site/i18n/` into what Zola
//! reads; it refuses a word that lacks a language. `check` reads the built pages and refuses
//! a site that is not whole in both. `scripts/site-build.sh` runs both around `zola build`.

pub mod cases;
pub mod check;
pub mod code;
pub mod held;
pub mod html;
pub mod look;
pub mod model;
pub mod paper;
pub mod parts;
pub mod project;
pub mod relations;
pub mod results;
pub mod rules;
pub mod scripts;
pub mod suites;
pub mod topics;
pub mod typeset;
pub mod uses;

use std::fs;
use std::path::Path;

/// The languages, the default first. A language's pages live under its prefix.
pub const LANGS: [(&str, &str); 2] = [("en", ""), ("cs", "cs/")];
/// Where production serves the site.
/// With `ROOT` it is the `base_url` of site/config.toml, which a test compares.
pub const ORIGIN: &str = "https://weaponized.dev";
/// The path of the site under its origin.
pub const ROOT: &str = "/";

const USAGE: &str =
    "usage: weapon-site data <capabilities.json> <site dir> <commit> <built at> <openapi.json> <evidence dir> [demanded]
       weapon-site papers <site dir>
       weapon-site uses <capabilities.json> <site dir>
       weapon-site check <site dir>
       weapon-site look <site dir>
       weapon-site set <site dir>
       weapon-site passed <site dir> <evidence dir>";

/// Run one command; the answer is what to print, the error why the build must stop.
pub fn run(args: &[&str]) -> Result<String, String> {
    match args {
        ["data", caps, site, commit, built_at, openapi, evidence, rest @ ..]
            if matches!(rest, [] | ["demanded"]) =>
        {
            let evidence = (Path::new(evidence), !rest.is_empty());
            data(caps, Path::new(site), commit, built_at, openapi, evidence)
        }
        ["papers", site] => papers(Path::new(site)),
        ["uses", caps, site] => used(caps, Path::new(site)),
        ["check", site] => check::site(Path::new(site)),
        ["look", site] => look::site(Path::new(site)),
        ["set", site] => typeset::site(&Path::new(site).join("public")),
        ["passed", site, evidence] => passed(Path::new(site), Path::new(evidence)),
        _ => Err(USAGE.into()),
    }
}

fn data(
    caps: &str,
    site: &Path,
    commit: &str,
    built_at: &str,
    openapi: &str,
    (evidence, demanded): (&Path, bool),
) -> Result<String, String> {
    let caps: serde_json::Value =
        serde_json::from_str(&read(Path::new(caps))?).map_err(|e| format!("{caps}: {e}"))?;
    let openapi: serde_json::Value =
        serde_json::from_str(&read(Path::new(openapi))?).map_err(|e| format!("{openapi}: {e}"))?;
    let words = read(&site.join("i18n/site.toml"))?;
    let mut words = model::load(&model::with_routes(&words, &openapi)?)?;
    let about = read(&site.join("i18n/capabilities.toml"))?;
    let about = model::load(&model::with_comments(&about, &caps)?)?;
    let root = site.join("..");
    let mut tests = suites::found(&root)?;
    let known = results::join(&mut tests, evidence, commit, demanded)?;
    let evidence = suites::Evidence {
        tests,
        known,
        operations: project::operations(&openapi)?,
        twins: suites::twins(&root)?,
    };
    let langs = words.by_lang[0]["code"]["langs"].as_object().cloned();
    let langs = langs.unwrap_or_default();
    showing(&mut words, &root, &langs)?;
    let held = rules::held(&root, &evidence)?;
    let every = caps.as_array().cloned().unwrap_or_default();
    let uses = serde_json::json!(uses::found(&root, &every, &held, &evidence)?);
    let held = serde_json::Value::from(held);
    for (i, lang) in words.by_lang.iter_mut().enumerate() {
        let table = held::operations(site, &evidence, i)?;
        lang["tests"]["services"] = held::services(&root, &evidence, &table, i)?;
        lang["tests"]["operations"] = table;
        lang["rules"]["all"] = held.clone();
        lang["uses"]["all"] = uses.clone();
    }
    let (topics, cases) = articles(site, &root, &langs)?;
    // A relation that leads nowhere is the cause of works nothing cites: it is told first.
    project::relations(&topics, &cases)?;
    let mut faults = topics.unused(&cases.cited());
    faults.extend(cases.papers());
    faults.extend(evidence.missing(topics.tests().into_iter().chain(cases.tests())));
    faults.extend(evidence.strange(topics.operations().into_iter().chain(cases.operations())));
    let files = topics.files().into_iter().chain(cases.files());
    faults.extend(evidence.whole_files(files));
    if !faults.is_empty() {
        return Err(format!("i18n:\n  {}", faults.join("\n  ")));
    }
    let files = project::files(
        &caps, &words, &about, &topics, &cases, &openapi, &evidence, commit, built_at,
    );
    let files = files?;
    for made in ["content", "data", "static/data"] {
        let dir = site.join(made);
        if dir.exists() {
            told(&dir, fs::remove_dir_all(&dir))?;
        }
    }
    for (path, text) in &files {
        let path = site.join(path);
        let dir = path.parent().unwrap_or(site);
        told(dir, fs::create_dir_all(dir))?;
        told(&path, fs::write(&path, text))?;
    }
    Ok(format!("site data: {} files", files.len()))
}

/// Every article of the site: the topics, the use cases, the applications and the services.
fn articles(
    site: &Path,
    root: &Path,
    langs: &serde_json::Map<String, serde_json::Value>,
) -> Result<(topics::Topics, cases::Cases), String> {
    let shown = |path: &str| read(&root.join(path));
    type Held = Result<Vec<(String, String)>, String>;
    let filled = |dir: &str, held: fn(&Path) -> Held| -> Held {
        let one = |(id, text): (String, String)| {
            let text = code::expand(&format!("i18n/{dir}/{id}.toml"), &text, langs, shown)?;
            Ok((id, text))
        };
        let list = held(&site.join("i18n").join(dir))?;
        list.into_iter().map(one).collect()
    };
    let references = read(&site.join("i18n/references.toml"))?;
    let topic_texts = filled("topics", texts)?;
    let topics = topics::load(&references, &topic_texts)?;
    let papers = filled("use-cases", maybe_texts)?;
    let applications = filled("applications", maybe_texts)?;
    let services = filled("services", maybe_texts)?;
    let services: Vec<_> = services
        .into_iter()
        .map(|(id, text)| Ok((id, with_registers(&text, root)?)))
        .collect::<Result<_, String>>()?;
    let cases = cases::load(&references, &papers, &applications, &services)?;
    Ok((topics, cases))
}

/// A service that names the `pack` of its cases shows the registers that weapon asks for there. They
/// stand in that one file, so the page and the program cannot tell two different lists.
fn with_registers(text: &str, root: &Path) -> Result<String, String> {
    let mut service: toml::Table = match text.parse() {
        Ok(service) => service,
        // What is wrong with it is told with all the other articles.
        Err(_) => return Ok(text.into()),
    };
    let Some(pack) = service.get("pack").and_then(toml::Value::as_str) else {
        return Ok(text.into());
    };
    let path = root.join(format!("crates/weapon-cases/packs/{pack}.toml"));
    let pack: toml::Table = read(&path)?
        .parse()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let Some(registers) = pack.get("register").and_then(toml::Value::as_array) else {
        return Err(format!("{}: it names no register", path.display()));
    };
    let mut registers = registers.clone();
    // How many people it is asked about is for the case, not for the page.
    for register in registers.iter_mut().filter_map(toml::Value::as_table_mut) {
        register.remove("least");
    }
    service.insert("registers".into(), registers.into());
    Ok(service.to_string())
}

/// What every article still lacks to be a paper, as JSON. scripts/gates/papers.mjs compares it with
/// its baseline, which only shrinks.
fn papers(site: &Path) -> Result<String, String> {
    // The words of the site are whole only with the OpenAPI document; its languages of code are.
    let words = read(&site.join("i18n/site.toml"))?;
    let words: toml::Table = words.parse().map_err(|e| format!("i18n/site.toml: {e}"))?;
    let words = serde_json::json!(words);
    let langs = words["code"]["langs"].as_object().cloned();
    let (topics, cases) = articles(site, &site.join(".."), &langs.unwrap_or_default())?;
    let all = cases.records().into_iter().chain([topics.records()]);
    let mut out = Vec::new();
    for (family, articles) in all {
        for (id, words) in articles {
            out.extend(paper::findings(&format!("{}/{id}", family.path()), words));
        }
    }
    Ok(serde_json::json!(out).to_string())
}

/// The capabilities that nothing but a hand runs, as JSON. scripts/gates/uses.mjs compares it with its
/// baseline, which only shrinks.
fn used(caps: &str, site: &Path) -> Result<String, String> {
    let caps: Vec<serde_json::Value> =
        serde_json::from_str(&read(Path::new(caps))?).map_err(|e| format!("{caps}: {e}"))?;
    let root = site.join("..");
    read(&root.join(".ai/repo/ci/gates.yaml"))?; // elsewhere nothing would hold anything
    let tests = suites::found(&root)?;
    let evidence = suites::Evidence {
        tests,
        ..Default::default()
    };
    let uses = uses::found(&root, &caps, &[], &evidence)?;
    let alone = uses.iter().filter(|(_, u)| u["state"] == "by_hand");
    let alone =
        alone.map(|(id, _)| serde_json::json!({ "check": "uses", "finding": id, "why": [] }));
    Ok(serde_json::Value::from_iter(alone).to_string())
}

/// The last look before the site is published. Its pages say of the tests that run on them that they
/// passed; the logs of those tests have to say the same, of the same commit and of the same tests.
fn passed(site: &Path, evidence: &Path) -> Result<String, String> {
    let public = site.join("public/data/tests.json");
    let shown: serde_json::Value =
        serde_json::from_str(&read(&public)?).map_err(|e| format!("{}: {e}", public.display()))?;
    let tests = suites::found(&site.join(".."))?;
    let all = results::confirm(&tests, &shown, evidence)?;
    Ok(format!(
        "site results: {all} tests ran on this build, all passed"
    ))
}

/// Give the landing the code of the examples it names, and the page of the editor all pipelines.
fn showing(
    words: &mut model::Words,
    root: &Path,
    langs: &serde_json::Map<String, serde_json::Value>,
) -> Result<(), String> {
    let file = |path: &str| read(&root.join(path));
    let pipelines = root.join("examples/pipelines");
    let mut names: Vec<String> = Vec::new();
    for entry in told(&pipelines, fs::read_dir(&pipelines))?.flatten() {
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    let every = names.iter().map(|name| {
        let path = format!("examples/pipelines/{name}");
        Ok(serde_json::json!({ "path": path, "code": file(&path)?.trim_end() }))
    });
    let every: Vec<serde_json::Value> = every.collect::<Result<_, String>>()?;
    for lang in &mut words.by_lang {
        let tabs = lang["surfaces"]["tabs"].as_array_mut();
        for tab in tabs.into_iter().flatten() {
            let named = code::fill(tab, langs, file);
            named.map_err(|why| format!("i18n/site.toml, surfaces.tabs: {why}"))?;
        }
        let named = code::fill(&mut lang["start"], langs, file);
        named.map_err(|why| format!("i18n/site.toml, start: {why}"))?;
        lang["examples"] = every.clone().into();
    }
    Ok(())
}

/// The TOML files of an optional folder, or nothing when the folder is not there: use cases,
/// applications and services are content a site may carry or not, unlike the topics it must explain.
fn maybe_texts(dir: &Path) -> Result<Vec<(String, String)>, String> {
    if dir.exists() {
        texts(dir)
    } else {
        Ok(Vec::new())
    }
}

/// The TOML files of a folder: the name without its ending, and the text.
fn texts(dir: &Path) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for entry in told(dir, fs::read_dir(dir))?.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "toml") {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            out.push((name.into_owned(), read(&path)?));
        }
    }
    out.sort();
    Ok(out)
}

pub(crate) fn read(path: &Path) -> Result<String, String> {
    told(path, fs::read_to_string(path))
}

fn told<T>(path: &Path, done: std::io::Result<T>) -> Result<T, String> {
    done.map_err(|e| format!("{}: {e}", path.display()))
}
