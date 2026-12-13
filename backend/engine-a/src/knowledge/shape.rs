use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use std::fmt;

#[derive(Clone, Copy)]
enum Shape {
    Object,
    Records,
    Leaf,
}
impl Shape {
    fn member(key: &str) -> Self {
        match key {
            "cards" | "statuses" | "contexts" | "base_rows" | "overrides" | "templates"
            | "verdicts" | "texts" => Self::Records,
            "rules" | "four_weights" | "turn_weights" | "bounds" | "numerators" | "low"
            | "middle" | "high" => Self::Object,
            _ => Self::Leaf,
        }
    }
}
impl<'de> DeserializeSeed<'de> for Shape {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        match self {
            Self::Object => d.deserialize_map(self),
            Self::Records => d.deserialize_seq(self),
            Self::Leaf => serde::Deserialize::deserialize(d)
                .map(|_: IgnoredAny| ())
                .map(|_| ()),
        }
    }
}
impl<'de> Visitor<'de> for Shape {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("v1 object or record array")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(key) = map.next_key::<String>()? {
            // The typed pass has already rejected every unrecognized member. Nullable
            // rule groups may contain null. The surrounding object still has a fixed shape.
            if matches!(key.as_str(), "four_weights" | "turn_weights" | "bounds") {
                map.next_value_seed(NullableObject)?;
            } else {
                map.next_value_seed(Shape::member(&key))?;
            }
        }
        Ok(())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
        while seq.next_element_seed(Shape::Object)?.is_some() {}
        Ok(())
    }
}
struct NullableObject;
impl<'de> DeserializeSeed<'de> for NullableObject {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_option(self)
    }
}
impl<'de> Visitor<'de> for NullableObject {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("object or null")
    }
    fn visit_none<E: serde::de::Error>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        Shape::Object.deserialize(d)
    }
}
pub(super) fn check(input: &[u8]) -> Result<(), super::Diagnostic> {
    let mut d = serde_json::Deserializer::from_slice(input);
    let mut track = serde_path_to_error::Track::new();
    Shape::Object
        .deserialize(serde_path_to_error::Deserializer::new(&mut d, &mut track))
        .map_err(|_| {
            super::Diagnostic::new(
                super::DiagnosticCode::InvalidValue,
                format!("input/{}", track.path()),
                "shape",
            )
        })
}
