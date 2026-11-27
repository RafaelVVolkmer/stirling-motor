//! Validate the editable XML and compile constant-time message lookups.
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fmt::Write,
    fs,
    path::PathBuf,
};
use xmltree::Element;

/// Collect numbered substitution slots for translation parity checks.
fn slots(text: &str) -> BTreeSet<usize> {
    let mut result = BTreeSet::new();
    for tail in text.split('{').skip(1) {
        let (slot, _) = tail.split_once('}').expect("Unclosed message argument");
        result.insert(slot.parse().expect("Expected a numbered message argument"));
    }
    result
}

/// Compile plain text only. Escaping belongs to the HTML or SVG output boundary.
fn main() {
    const PATH: &str = "locales/ui.xml";
    println!("cargo:rerun-if-changed={PATH}");
    let root = Element::parse(fs::File::open(PATH).unwrap()).expect("Invalid locale XML");
    assert_eq!(root.name, "messages");
    assert_eq!(root.attributes["version"], "1");
    let mut defaults = BTreeMap::new();
    let mut generated =
        String::from("fn translations(key: &str) -> [&'static str; 3] { match key {\n");
    for message in root.children.iter().filter_map(|node| node.as_element()) {
        assert_eq!(message.name, "message");
        let id = &message.attributes["id"];
        let children: Vec<_> = message
            .children
            .iter()
            .filter_map(|n| n.as_element())
            .collect();
        assert_eq!(children.len(), 3, "Invalid languages at {id}");
        let values = ["pt", "en", "es"].map(|lang| {
            let child = message
                .get_child(lang)
                .unwrap_or_else(|| panic!("Missing {lang} at {id}"));
            assert!(
                !child.children.iter().any(|n| n.as_element().is_some()),
                "Markup at {id}"
            );
            let value = child.get_text().unwrap().into_owned();
            assert!(!value.trim().is_empty(), "Empty {lang} at {id}");
            value
        });
        assert!(
            values.iter().all(|s| slots(s) == slots(&values[0])),
            "Different arguments at {id}"
        );
        assert!(
            defaults.insert(id.clone(), values[0].clone()).is_none(),
            "Duplicate {id}"
        );
        writeln!(generated, "{id:?} => {values:?},").unwrap();
    }
    generated.push_str("_ => panic!(\"Unknown UI message: {}\", key), } }");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("messages.rs"), generated).unwrap();
    fs::write(
        out.join("ui-defaults.json"),
        serde_json::to_vec(&defaults).unwrap(),
    )
    .unwrap();
}
