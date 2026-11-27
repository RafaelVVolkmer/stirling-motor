//! Presentation language for this browser instance or native rendering thread.
use std::cell::Cell;
include!(concat!(env!("OUT_DIR"), "/messages.rs"));

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Portuguese,
    English,
    Spanish,
}

thread_local! { static ACTIVE: Cell<Language> = const { Cell::new(Language::Portuguese) }; }

impl Language {
    /// Recognize supported BCP 47 language families.
    pub fn parse(tag: &str) -> Option<Self> {
        match tag.split('-').next()?.to_ascii_lowercase().as_str() {
            "pt" => Some(Self::Portuguese),
            "en" => Some(Self::English),
            "es" => Some(Self::Spanish),
            _ => None,
        }
    }
    /// BCP 47 tag used for the document and stored preference.
    pub fn tag(self) -> &'static str {
        match self {
            Self::Portuguese => "pt-BR",
            Self::English => "en",
            Self::Spanish => "es",
        }
    }
    /// Select a presentation language without changing experiment state.
    pub fn activate(self) {
        ACTIVE.set(self);
    }
    /// Return the language used by the current render pass.
    pub fn current() -> Self {
        ACTIVE.get()
    }
}

/// Resolve a stable XML message ID.
pub fn tr(key: &str) -> &'static str {
    translations(key)[Language::current() as usize]
}

/// Insert positional values, allowing translators to reorder them.
pub fn message(key: &str, values: &[&str]) -> String {
    let mut parts = tr(key).split('{');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (index, rest) = part.split_once('}').unwrap();
        out.push_str(values[index.parse::<usize>().unwrap()]);
        out.push_str(rest);
    }
    out
}

/// Format the decimal separator only for displayed numbers.
pub fn decimal(value: String) -> String {
    if Language::current() == Language::English {
        value
    } else {
        value.replace('.', ",")
    }
}

/// Look up the short label attached to each part in the engine drawing.
pub fn scene_key(component: &str) -> String {
    match component {
        "hot" => "scene.hot".into(),
        "displacer" => "scene.displacer".into(),
        _ => format!("part.{component}"),
    }
}
