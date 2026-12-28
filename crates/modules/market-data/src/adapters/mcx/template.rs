//! The list of messages that MCX publishes: which fields each kind has, and how each field is packed. It is an XML
//! file, and packets cannot be read without it.

use std::collections::HashMap;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

/// Whether a field is written when it can be known without it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operator {
    /// Always written.
    None,
    /// Never written, the list has the value.
    Constant,
    /// The value of the list, unless another one is written.
    Default,
    /// The value of the field before, unless another one is written.
    Copy,
    /// One more than the field before, unless another value is written.
    Increment,
    /// The difference to the field before is written.
    Delta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Unsigned,
    Signed,
    Decimal,
    Text,
    Bytes,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub kind: Kind,
    pub optional: bool,
    pub operator: Operator,
    /// The number in the list, for the kinds that are numbers.
    pub initial: Option<i64>,
    pub has_initial: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Field(Field),
    Group {
        name: String,
        optional: bool,
        parts: Vec<Part>,
    },
    /// The same parts several times.
    Sequence {
        name: String,
        length: Field,
        parts: Vec<Part>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    pub name: String,
    pub parts: Vec<Part>,
}

#[derive(Debug, Default)]
pub struct Templates(HashMap<u64, Template>);

impl Field {
    /// Whether one bit in front of the message says if the field is written.
    fn has_bit(&self) -> bool {
        match self.operator {
            Operator::None | Operator::Delta => false,
            Operator::Constant => self.optional,
            Operator::Default | Operator::Copy | Operator::Increment => true,
        }
    }
}

/// Whether bits stand in front of these parts.
pub fn have_bits(parts: &[Part]) -> bool {
    parts.iter().any(|part| match part {
        Part::Field(field) => field.has_bit(),
        Part::Group { optional, .. } => *optional,
        Part::Sequence { length, .. } => length.has_bit(),
    })
}

/// An element whose end has not been read yet.
enum Open {
    Template(u64, Template),
    Field(Field, bool),
    Group {
        name: String,
        optional: bool,
        parts: Vec<Part>,
    },
    Sequence {
        name: String,
        optional: bool,
        length: Option<Field>,
        parts: Vec<Part>,
    },
    /// The outermost element, and the operator inside a field.
    Other,
}

impl Templates {
    pub fn get(&self, number: u64) -> Option<&Template> {
        self.0.get(&number)
    }

    /// Whatever is not known here is refused: read in a wrong way, every price after it would be wrong.
    pub fn read(xml: &str) -> Result<Self, String> {
        let mut reader = Reader::from_str(xml);
        let mut open: Vec<Open> = Vec::new();
        let mut out = Self::default();
        loop {
            let ends = match reader.read_event().map_err(|e| e.to_string())? {
                Event::Eof => break,
                Event::Start(element) => {
                    let new = start(&element, open.last_mut())?;
                    open.push(new);
                    false
                }
                Event::Empty(element) => {
                    let new = start(&element, open.last_mut())?;
                    open.push(new);
                    true
                }
                Event::End(_) => true,
                _ => false,
            };
            if ends && let Some(done) = open.pop() {
                out.finish(done, open.last_mut())?;
            }
        }
        if out.0.is_empty() { Err("it contains no messages".into()) } else { Ok(out) }
    }

    fn finish(&mut self, done: Open, inside: Option<&mut Open>) -> Result<(), String> {
        let part = match done {
            Open::Other => return Ok(()),
            Open::Template(number, template) => {
                self.0.insert(number, template);
                return Ok(());
            }
            Open::Field(field, true) => {
                let Some(Open::Sequence { length, .. }) = inside else {
                    return Err("a length stands outside a sequence".into());
                };
                *length = Some(field);
                return Ok(());
            }
            Open::Field(field, false) => Part::Field(field),
            Open::Group { name, optional, parts } => Part::Group { name, optional, parts },
            Open::Sequence { name, optional, length, parts } => {
                let length = length.unwrap_or_else(|| Field::new(format!("{name} length"), Kind::Unsigned, optional));
                Part::Sequence { name, length: Field { optional, ..length }, parts }
            }
        };
        match inside {
            Some(
                Open::Template(_, Template { parts, .. }) | Open::Group { parts, .. } | Open::Sequence { parts, .. },
            ) => parts.push(part),
            _ => return Err("a field stands outside a message".into()),
        }
        Ok(())
    }
}

impl Field {
    fn new(name: String, kind: Kind, optional: bool) -> Self {
        Self { name, kind, optional, operator: Operator::None, initial: None, has_initial: false }
    }
}

fn start(element: &BytesStart, inside: Option<&mut Open>) -> Result<Open, String> {
    let tag = element.local_name();
    let tag: &str = tag.as_ref();
    let attribute =
        |name: &str| element.attributes().flatten().find(|a| a.key.as_ref() == name).map(|a| a.value.to_string());
    let name = attribute("name").unwrap_or_default();
    let optional = attribute("presence").as_deref() == Some("optional");
    let field = |kind| Open::Field(Field::new(name.clone(), kind, optional), tag == "length");
    let mut operator = |operator| {
        let Some(Open::Field(field, _)) = inside else { return Err(format!("<{tag}> stands outside a field")) };
        let value = attribute("value");
        let is_number = matches!(field.kind, Kind::Unsigned | Kind::Signed);
        if operator == Operator::Delta && matches!(field.kind, Kind::Text | Kind::Bytes)
            || field.kind == Kind::Decimal && value.is_some()
        {
            return Err(format!("the field {} is packed in an unknown way", field.name));
        }
        field.operator = operator;
        field.has_initial = value.is_some();
        if is_number && let Some(value) = value {
            let number = value.parse().map_err(|_| format!("the field {} starts at {value}", field.name))?;
            field.initial = Some(number);
        }
        Ok(Open::Other)
    };
    match tag {
        "templates" => Ok(Open::Other),
        "template" => {
            let number = attribute("id").and_then(|id| id.parse().ok());
            let number = number.ok_or_else(|| format!("the message {name} has no number"))?;
            Ok(Open::Template(number, Template { name, parts: Vec::new() }))
        }
        "sequence" => Ok(Open::Sequence { name, optional, length: None, parts: Vec::new() }),
        "group" => Ok(Open::Group { name, optional, parts: Vec::new() }),
        "uInt32" | "uInt64" | "length" => Ok(field(Kind::Unsigned)),
        "int32" | "int64" => Ok(field(Kind::Signed)),
        "decimal" => Ok(field(Kind::Decimal)),
        "string" => Ok(field(Kind::Text)),
        "byteVector" => Ok(field(Kind::Bytes)),
        "constant" => operator(Operator::Constant),
        "default" => operator(Operator::Default),
        "copy" => operator(Operator::Copy),
        "increment" => operator(Operator::Increment),
        "delta" => operator(Operator::Delta),
        _ => Err(format!("<{tag}> is not known")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_becomes_messages_with_their_parts() {
        let list = Templates::read(
            r#"<templates><template name="Price" id="7">
                 <uInt32 name="Kind"><constant value="3"/></uInt32>
                 <decimal name="Last" presence="optional"><delta/></decimal>
                 <sequence name="Entries"><length name="Count"/><int64 name="Time"><copy/></int64></sequence>
                 <group name="More" presence="optional"><string name="Text"/></group>
               </template></templates>"#,
        )
        .unwrap();
        let price = list.get(7).unwrap();
        assert_eq!((price.name.as_str(), price.parts.len()), ("Price", 4));
        let Part::Field(kind) = &price.parts[0] else { panic!("a field") };
        assert_eq!((kind.operator, kind.initial), (Operator::Constant, Some(3)));
        let Part::Sequence { length, parts, .. } = &price.parts[2] else { panic!("a sequence") };
        assert_eq!(length.name, "Count");
        assert!(have_bits(parts) && have_bits(&price.parts), "the copied field and the optional group have bits");
        assert!(list.get(8).is_none());
    }

    #[test]
    fn what_is_not_known_is_refused_with_a_reason() {
        let reason = |xml: &str| Templates::read(xml).unwrap_err();
        assert_eq!(reason("<templates/>"), "it contains no messages");
        assert!(reason(r#"<template id="1"><set name="x"/></template>"#).contains("<set> is not known"));
        assert!(reason(r#"<template id="1"><string name="x"><tail/></string></template>"#).contains("<tail>"));
        assert!(reason(r#"<template name="x"/>"#).contains("has no number"));
        assert!(reason(r#"<template id="1"><string name="x"><delta/></string></template>"#).contains("unknown way"));
    }
}
