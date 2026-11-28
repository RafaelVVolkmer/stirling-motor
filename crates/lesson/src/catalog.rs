//! Formula text and units resolve against observables of the physical engine.
use serde::{Deserialize, Deserializer};
use std::{collections::BTreeMap, sync::OnceLock};
use stirling_experiment::quantities::{self, Quantity};

#[derive(Deserialize)]
pub struct Catalog {
    pub parts: BTreeMap<String, Part>,
    pub angle_relations: Part,
}
#[derive(Deserialize)]
pub struct Part {
    pub title: String,
    pub relations: Vec<Relation>,
}
pub struct Expression(Vec<Token>);
enum Token {
    Literal(String),
    Quantity(&'static Quantity),
}
impl Expression {
    pub fn format(&self, value: impl Fn(&Quantity) -> String) -> String {
        let mut text = String::new();
        for token in &self.0 {
            match token {
                Token::Literal(s) => text.push_str(s),
                Token::Quantity(q) => text.push_str(&value(q)),
            }
        }
        text
    }
    pub fn quantities(&self) -> impl Iterator<Item = &'static Quantity> + '_ {
        self.0.iter().filter_map(|token| match token {
            Token::Quantity(q) => Some(*q),
            _ => None,
        })
    }
}
impl<'de> Deserialize<'de> for Expression {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let source = String::deserialize(d)?;
        let mut rest = source.as_str();
        let mut tokens = Vec::new();
        while let Some((prefix, tail)) = rest.split_once('$') {
            tokens.push(Token::Literal(prefix.to_owned()));
            let n = tail
                .find(|ch: char| !ch.is_ascii_lowercase() && ch != '_')
                .unwrap_or(tail.len());
            let key = &tail[..n];
            let q = quantities::get(key)
                .ok_or_else(|| serde::de::Error::custom(format!("Grandeza desconhecida: {key}")))?;
            tokens.push(Token::Quantity(q));
            rest = &tail[n..];
        }
        tokens.push(Token::Literal(rest.to_owned()));
        Ok(Self(tokens))
    }
}
fn quantity<'de, D: Deserializer<'de>>(d: D) -> Result<&'static Quantity, D::Error> {
    let key = String::deserialize(d)?;
    quantities::get(&key)
        .ok_or_else(|| serde::de::Error::custom(format!("Grandeza desconhecida: {key}")))
}
#[derive(Deserialize)]
pub struct Relation {
    #[serde(deserialize_with = "quantity")]
    pub result: &'static Quantity,
    pub title: String,
    pub expression: Expression,
    pub effect: String,
    pub explanation: String,
}
impl Catalog {
    pub fn parse(json: &str) -> Result<Self, String> {
        let c: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        for (k, n) in [
            ("crank", 5),
            ("flywheel", 5),
            ("wires", 5),
            ("nylon", 5),
            ("cap", 4),
            ("piston", 6),
            ("displacer", 5),
            ("gas", 10),
            ("chamber", 7),
            ("cold", 5),
            ("hot", 6),
            ("candle", 4),
            ("upper_shell", 3),
            ("lower_shell", 4),
        ] {
            if c.parts.get(k).is_none_or(|p| p.relations.len() != n) {
                return Err(format!("Catálogo incompleto em {k}"));
            }
        }
        if c.parts.len() != 14 || c.angle_relations.relations.len() != 9 {
            return Err("Catálogo incompleto".into());
        }
        Ok(c)
    }
    pub fn part(&self, selected: Option<&str>, angles: bool) -> &Part {
        if angles {
            &self.angle_relations
        } else {
            selected
                .and_then(|key| self.parts.get(key))
                .unwrap_or(&self.parts["gas"])
        }
    }
}
pub fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| {
        Catalog::parse(include_str!("../content/equations.json")).expect("catálogo físico")
    })
}
#[test]
fn unknown_observables_are_rejected() {
    assert!(
        Catalog::parse(&include_str!("../content/equations.json").replace("$omega", "$missing"))
            .is_err()
    );
}
