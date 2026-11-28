//! Retained SVG panel: rebuild on topology changes, patch only changed values.
//! Parsing stays in Rust; static chart paths/equations keep their DOM nodes.

#[derive(Debug, PartialEq)]
struct Node<'a> {
    tag: &'a str,
    parent: Option<usize>,
    attrs: Vec<(&'a str, &'a str)>,
    text: Option<&'a str>,
}

fn snapshot(markup: &str) -> Option<Vec<Node<'_>>> {
    let mut nodes = Vec::new();
    let mut stack = Vec::new();
    let mut rest = markup;
    while !rest.trim().is_empty() {
        rest = rest.trim_start().strip_prefix('<')?;
        let end = rest.find('>')?;
        let head = &rest[..end];
        rest = &rest[end + 1..];
        if let Some(tag) = head.strip_prefix('/') {
            let parent = stack.pop()?;
            if nodes.get(parent).map(|n: &Node<'_>| n.tag) != Some(tag) {
                return None;
            }
            continue;
        }
        let closed = head.ends_with('/');
        let mut attrs = head.trim_end_matches('/').trim_end();
        let tag_end = attrs.find(char::is_whitespace).unwrap_or(attrs.len());
        let tag = &attrs[..tag_end];
        if !matches!(
            tag,
            "g" | "path" | "circle" | "rect" | "text" | "foreignObject"
        ) {
            return None;
        }
        attrs = &attrs[tag_end..];
        let mut attributes = Vec::new();
        while !attrs.trim().is_empty() {
            attrs = attrs.trim_start();
            let equals = attrs.find('=')?;
            let name = attrs[..equals].trim_end();
            if name.is_empty() || name.chars().any(char::is_whitespace) {
                return None;
            }
            attrs = attrs[equals + 1..].trim_start();
            let quote = attrs.chars().next()?;
            if quote != '\'' && quote != '"' {
                return None;
            }
            attrs = &attrs[1..];
            let end = attrs.find(quote)?;
            attributes.push((name, &attrs[..end]));
            attrs = &attrs[end + 1..];
        }
        let leaf_end = match tag {
            "text" => Some("</text>"),
            "foreignObject" => Some("</foreignObject>"),
            _ => None,
        };
        let text = if let Some(close) = leaf_end.filter(|_| !closed) {
            let end = rest.find(close)?;
            let text = &rest[..end];
            rest = &rest[end + close.len()..];
            Some(text)
        } else {
            None
        };
        nodes.push(Node {
            tag,
            parent: stack.last().copied(),
            attrs: attributes,
            text,
        });
        if !closed && leaf_end.is_none() {
            stack.push(nodes.len() - 1);
        }
    }
    if stack.is_empty() { Some(nodes) } else { None }
}

fn same_topology(a: &[Node<'_>], b: &[Node<'_>]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.tag == b.tag
                && a.parent == b.parent
                && a.text.is_some() == b.text.is_some()
                && a.attrs.len() == b.attrs.len()
                && a.attrs.iter().zip(&b.attrs).all(|(a, b)| a.0 == b.0)
        })
}

trait PanelTarget {
    type Error;
    fn len(&self) -> usize;
    fn rebuild(&mut self, markup: &str) -> Result<(), Self::Error>;
    fn attr(&mut self, index: usize, name: &str, value: &str) -> Result<(), Self::Error>;
    fn text(&mut self, index: usize, markup: &str);
}

struct RetainedPanel<T> {
    target: T,
    markup: String,
}
impl<T: PanelTarget> RetainedPanel<T> {
    fn update(&mut self, markup: String) -> Result<(), T::Error> {
        if self.markup == markup {
            return Ok(());
        }
        let result = self.apply(&markup);
        match result {
            Ok(()) => {
                self.markup = markup;
                Ok(())
            }
            Err(error) => {
                self.markup.clear();
                Err(error)
            }
        }
    }

    fn apply(&mut self, markup: &str) -> Result<(), T::Error> {
        let previous = snapshot(&self.markup);
        let next = snapshot(markup);
        if let (Some(previous), Some(next)) = (&previous, &next)
            && self.target.len() == previous.len()
            && same_topology(previous, next)
        {
            for (index, (a, b)) in previous.iter().zip(next).enumerate() {
                for ((_, old), (name, value)) in a.attrs.iter().zip(&b.attrs) {
                    if old != value {
                        self.target.attr(index, name, &unescape(value))?;
                    }
                }
                if a.text != b.text {
                    self.target.text(index, b.text.unwrap_or(""));
                }
            }
            return Ok(());
        }
        self.target.rebuild(markup)
    }
}

fn unescape(value: &str) -> std::borrow::Cow<'_, str> {
    if !value.contains('&') {
        return value.into();
    }
    value
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
        .into()
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::*;
    use wasm_bindgen::{JsCast, JsValue};
    use web_sys::Element;

    struct DomTarget {
        root: Element,
        elements: Vec<Element>,
    }

    impl PanelTarget for DomTarget {
        type Error = JsValue;
        fn len(&self) -> usize {
            self.elements.len()
        }
        fn attr(&mut self, index: usize, name: &str, value: &str) -> Result<(), JsValue> {
            self.elements[index].set_attribute(name, value)
        }
        fn text(&mut self, index: usize, markup: &str) {
            self.elements[index].set_inner_html(markup);
        }
        fn rebuild(&mut self, markup: &str) -> Result<(), JsValue> {
            self.root.set_inner_html(markup);
            // Exclude tspans: a text element's rich content is one leaf value.
            let nodes = self
                .root
                .query_selector_all("g,path,circle,rect,text,foreignObject")?;
            self.elements = (0..nodes.length())
                .map(|i| nodes.item(i).unwrap().dyn_into())
                .collect::<Result<Vec<Element>, _>>()?;
            Ok(())
        }
    }

    pub(crate) struct SvgPanel {
        panel: RetainedPanel<DomTarget>,
    }

    impl SvgPanel {
        pub(crate) fn new(root: Element) -> Self {
            Self {
                panel: RetainedPanel {
                    target: DomTarget {
                        root,
                        elements: Vec::new(),
                    },
                    markup: String::new(),
                },
            }
        }

        pub(crate) fn update(&mut self, markup: String) -> Result<(), JsValue> {
            self.panel.update(markup)
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(crate) use browser::SvgPanel;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspector_retains_cards_and_graphs_as_the_reading_changes() {
        use crate::{panels::inspector_svg, player::InspectorView};
        let mut player = player();
        for (part, formula, view) in [
            (Some("piston"), Some(0), InspectorView::Formulas),
            (Some("crank"), Some(0), InspectorView::Formulas),
            (Some("crank"), Some(1), InspectorView::Formulas),
            (None, None, InspectorView::Angles),
            (None, Some(2), InspectorView::Angles),
        ] {
            player.seek_chapter(0);
            player.selected = part.map(str::to_owned);
            player.inspector_view = view;
            player.formula = formula;
            let (initial, height) = inspector_svg(&player.request());
            let nodes = snapshot(&initial).expect("valid initial inspector SVG");
            for angle in 1..12 {
                player.seek_chapter(angle);
                player.selected = part.map(str::to_owned);
                player.inspector_view = view;
                player.formula = formula;
                let (markup, next_height) = inspector_svg(&player.request());
                let next = snapshot(&markup).expect("valid live inspector SVG");
                assert_eq!(
                    height, next_height,
                    "readouts must not shift the panel at {angle}"
                );
                assert!(
                    same_topology(&nodes, &next),
                    "inspector topology changed: {part:?}, {formula:?}, {view:?}, {angle}"
                );
            }
        }
    }

    fn player() -> crate::player::PlayerState {
        crate::player::PlayerState::new(crate::player::Manifest::bundled().unwrap())
    }
    fn markup(player: &mut crate::player::PlayerState, stage: usize, part: Option<&str>) -> String {
        player.seek_chapter(stage);
        player.selected = part.map(str::to_owned);
        player.formula = Some(0);
        crate::panels::inspector_svg(&player.request()).0
    }
    #[derive(Default)]
    struct MockTarget {
        attrs: Vec<Vec<(String, String)>>,
        texts: Vec<Option<String>>,
        rebuilds: usize,
        patches: usize,
        fail: bool,
    }
    impl PanelTarget for MockTarget {
        type Error = ();
        fn len(&self) -> usize {
            self.attrs.len()
        }
        fn rebuild(&mut self, markup: &str) -> Result<(), ()> {
            let nodes = snapshot(markup).ok_or(())?;
            self.rebuilds += 1;
            self.attrs = nodes
                .iter()
                .map(|n| {
                    n.attrs
                        .iter()
                        .map(|(k, v)| (k.to_string(), unescape(v).into_owned()))
                        .collect()
                })
                .collect();
            self.texts = nodes.iter().map(|n| n.text.map(str::to_owned)).collect();
            Ok(())
        }
        fn attr(&mut self, i: usize, name: &str, value: &str) -> Result<(), ()> {
            if self.fail {
                self.fail = false;
                return Err(());
            }
            self.patches += 1;
            self.attrs[i].iter_mut().find(|(k, _)| k == name).unwrap().1 = value.into();
            Ok(())
        }
        fn text(&mut self, i: usize, markup: &str) {
            self.patches += 1;
            self.texts[i] = Some(markup.into());
        }
    }

    #[test]
    fn patches_match_a_full_rebuild_and_recover_from_dom_errors() {
        let mut player = player();
        let mut panel = RetainedPanel {
            target: MockTarget::default(),
            markup: String::new(),
        };
        let mut seed = 0x3141_5926_u64;
        for i in 0..720 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let svg = markup(
                &mut player,
                seed as usize % 12,
                if i % 240 < 120 {
                    None
                } else {
                    Some("flywheel")
                },
            );
            panel.update(svg.clone()).unwrap();
            let mut reference = MockTarget::default();
            reference.rebuild(&svg).unwrap();
            assert_eq!(panel.target.attrs, reference.attrs);
            assert_eq!(panel.target.texts, reference.texts);
        }
        let svg = markup(&mut player, 3, None);
        panel.update(svg.clone()).unwrap();
        let writes = panel.target.patches;
        let rebuilds = panel.target.rebuilds;
        panel.update(svg).unwrap();
        assert_eq!(writes, panel.target.patches);
        assert_eq!(rebuilds, panel.target.rebuilds);
        panel.target.fail = true;
        assert!(panel.update(markup(&mut player, 4, None)).is_err());
        panel.update(markup(&mut player, 5, None)).unwrap();
        assert_eq!(panel.target.rebuilds, rebuilds + 1);
    }

    #[test]
    fn retains_chart_nodes_but_detects_changes_in_structure() {
        let a =
            snapshot("<g id='p'><text x='1'>p &lt; q<tspan>2</tspan></text><path d='M1 2'/></g>")
                .unwrap();
        let b =
            snapshot("<g id='p'><text x='2'>p &gt; q<tspan>3</tspan></text><path d='M1 2'/></g>")
                .unwrap();
        assert!(same_topology(&a, &b));
        assert_ne!(a[1].attrs, b[1].attrs);
        assert_ne!(a[1].text, b[1].text);
        assert_eq!(a[2], b[2]);
        assert!(!same_topology(&a, &snapshot("<g><rect/></g>").unwrap()));
        for invalid in [
            "<g>",
            "<g></path>",
            "<path x=2/>",
            "garbage",
            "<g><script/></g>",
            "<g/>>",
        ] {
            assert!(snapshot(invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn every_real_panel_parses_across_angles_and_selections() {
        let catalog: serde_json::Value = serde_json::from_str(include_str!(
            "../../../crates/lesson/content/equations.json"
        ))
        .unwrap();
        let mut player = player();
        let selections = std::iter::once(None).chain(
            catalog["parts"]
                .as_object()
                .unwrap()
                .keys()
                .map(|k| Some(k.as_str())),
        );
        for selected in selections {
            for chapter in 0..12 {
                player.seek_chapter(chapter);
                player.selected = selected.map(str::to_owned);
                for index in 0..crate::catalog::catalog()
                    .part(selected, false)
                    .relations
                    .len()
                {
                    player.formula = Some(index);
                    let (svg, _) = crate::panels::inspector_svg(&player.request());
                    assert!(snapshot(&svg).is_some(), "{selected:?} {index} {chapter}");
                }
            }
        }
    }

    #[test]
    fn fuzz_parser_with_truncated_and_mutated_real_svg() {
        let svg = markup(&mut player(), 3, None);
        let mut seed = 0x1234_5678_u64;
        for _ in 0..10_000 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let mut bytes = svg.as_bytes().to_vec();
            let index = seed as usize % bytes.len();
            if seed & 1 == 0 {
                bytes.truncate(index);
            } else {
                bytes[index] = (seed >> 32) as u8;
            }
            if let Ok(input) = std::str::from_utf8(&bytes) {
                let _ = snapshot(input);
            }
        }
    }
}
