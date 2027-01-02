//! The gate over the look, against what it must refuse.

use std::fs;
use weapon_site::look::{classes, code, colours, contrast, served, site, written};

const THEME: &str = include_str!("../../../styles/theme.css");

#[test]
fn the_theme_is_readable_in_light_and_dark() {
    assert_eq!(contrast(THEME), Vec::<String>::new());
}

#[test]
fn a_faint_or_missing_token_is_refused() {
    let faint = THEME.replace("--color-body: #c4c4cc;", "--color-body: #4a5250;");
    let faults = contrast(&faint);
    assert!(
        faults.iter().all(|f| f.contains("dark: body on ")),
        "{faults:?}"
    );
    assert_eq!(faults.len(), 5);
    let missing = THEME.replace("--color-on-brand", "--colour-on-brand");
    assert!(contrast(&missing)[0].contains("on-brand or brand is missing"));
}

#[test]
fn a_colour_outside_the_theme_is_refused() {
    let text =
        "a { color: #fff } b { border-color: #1A56DB } '#faq' '#a-1' url(#add_1) '#added' '#a'";
    let faults = colours("app.css", text);
    assert_eq!(faults.len(), 2, "{faults:?}");
    assert!(faults[1].contains("#1A56DB"));
}

#[test]
fn a_page_keeps_to_the_parts() {
    let page = |class: &str| classes("p", &format!("<p class=\"{class}\">x</p>"));
    for fine in [
        "panel p-4",
        "bg-neutral-primary text-heading",
        "rounded-full",
        "md:grid-cols-2",
        "",
    ] {
        assert_eq!(page(fine), Vec::<String>::new(), "{fine}");
    }
    for (bad, why) in [
        ("bg-gray-50", "no token"),
        ("dark:hover:text-blue-700/50", "no token"),
        ("text-white", "no token"),
        ("shadow-xs", "shadows"),
        ("md:rounded-lg", "corners"),
        ("focus:ring-4", "focus"),
    ] {
        assert!(page(bad)[0].contains(why), "{bad}");
    }
    assert!(classes("p", "<p style=\"color:red\">x</p>")[0].contains("of its own"));
}

#[test]
fn code_stands_only_in_its_component() {
    let page =
        |attrs: &str, held: &str| code("p", &format!("<pre{attrs}><code>{held}</code></pre>"));
    let marked = "<span class=\"tok-keyword\">let</span>";
    let none = Vec::<String>::new();
    assert_eq!(page(" data-code=\"sh\"", "ls"), none);
    assert_eq!(page(" data-code=\"rhai\"", marked), none);
    for (attrs, why) in [
        ("", "p: a <pre> outside the component Code"),
        (" data-code=\"\"", "p: a block of code names no language"),
        (
            " data-code=\"rhai\"",
            "p: a block of Rhai is not highlighted",
        ),
    ] {
        assert_eq!(page(attrs, "let"), [why]);
    }
}

#[test]
fn a_class_in_a_script_is_judged_like_one_in_a_page() {
    let script = "make('p', { className: `panel md:hover:shadow-lg ${on ? 'text-white' : ''}` }); \
                  el.className = 'rounded focus:ring bg-red-500 rounded-base';";
    let told = written("a.js", script).join("\n");
    for class in [
        "md:hover:shadow-lg",
        "text-white",
        "rounded",
        "focus:ring",
        "bg-red-500",
    ] {
        assert!(told.contains(&format!("a.js: `{class}`: ")), "{told}");
    }
    assert_eq!(told.lines().count(), 5, "{told}");
    // Names of the language are no classes.
    let code = "el.focus({ focus: true }); const shadowRoot = a ? rounded_up : white; x[':']";
    assert_eq!(written("a.js", code), Vec::<String>::new());
    // Every script that is served counts, but the libraries.
    let served = served(include_str!("../../weapon/src/pages.rs"));
    for name in ["parts.js", "live.js", "graph.js", "console.js", "webmcp.js"] {
        assert!(served.iter().any(|path| path.ends_with(name)), "{name}");
    }
    assert!(!served.iter().any(|path| path.ends_with("elk.js")));
}

#[test]
fn the_whole_site_is_judged() {
    let root = std::env::temp_dir().join(format!("weapon-look-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let base = root.join("site");
    let asked = weapon_site::run(&["look", base.to_str().unwrap()]);
    assert!(asked.unwrap_err().contains("theme.css"));
    fs::create_dir_all(root.join("styles")).unwrap();
    fs::create_dir_all(&base).unwrap();
    fs::write(root.join("styles/theme.css"), THEME).unwrap();
    assert!(site(&base).unwrap_err().contains("assets"));
    fs::create_dir_all(root.join("site/static/assets/vendor")).unwrap();
    let own = root.join("crates/weapon/assets");
    fs::create_dir_all(&own).unwrap();
    fs::create_dir_all(root.join("crates/weapon/src")).unwrap();
    assert!(site(&base).unwrap_err().contains("page.html"));
    fs::write(own.join("page.html"), "<p>x</p>").unwrap();
    assert!(site(&base).unwrap_err().contains("pages.rs"));
    let pages = "include_str!(\"../assets/webmcp.js\"), include_str!(\"../assets/elk.js\")";
    fs::write(root.join("crates/weapon/src/pages.rs"), pages).unwrap();
    assert!(site(&base).unwrap_err().contains("webmcp.js"));
    fs::write(own.join("webmcp.js"), "x").unwrap();
    assert!(site(&base).unwrap_err().contains("public"));
    fs::create_dir_all(root.join("site/public/cs")).unwrap();
    fs::write(root.join("site/static/assets/site.css"), "a{color:#fff}").unwrap();
    fs::write(root.join("site/static/assets/icon.svg"), "#0a0d10").unwrap();
    fs::write(root.join("site/public/robots.txt"), "no page").unwrap();
    fs::write(
        root.join("site/public/cs/index.html"),
        "<p class=\"panel\">x</p>",
    )
    .unwrap();
    assert!(site(&base).unwrap().contains("1 pages"));
    fs::write(root.join("site/static/assets/app.js"), "x = '#1a56db'").unwrap();
    fs::write(
        root.join("site/public/index.html"),
        "<p class=\"shadow-lg\">x</p><pre>ls</pre>",
    )
    .unwrap();
    fs::write(own.join("webmcp.js"), "y = '#0a0d10 bg-red-500'").unwrap();
    let faults = site(&base).unwrap_err();
    assert!(faults.starts_with("5 fault(s)"), "{faults}");
    fs::remove_dir_all(&root).unwrap();
}
