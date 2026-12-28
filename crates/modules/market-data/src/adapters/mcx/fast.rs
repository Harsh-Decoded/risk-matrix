//! Unpacks messages of FAST 1.1, the format of MCX's lines, with the list of messages in [`Templates`].
//!
//! Seven bits of every byte carry the content, the eighth marks the last byte of a value. A field that equals the one
//! before it is left out, and bits in front of the message say which ones are written.

use std::collections::HashMap;

use rust_decimal::Decimal;

use super::template::{Field, Kind, Operator, Part, Template, Templates, have_bits};

/// The message is damaged, or of a kind that the list does not have. Where the next one starts is not known.
#[derive(Debug, PartialEq, Eq)]
pub struct Damaged;

/// The number of a message without content that every sender knows: forget the fields before. It is part of the format
/// and not of the list.
const FORGET: u64 = 120;

#[derive(Debug, Clone, PartialEq)]
pub enum Value<'t> {
    /// Left out on purpose.
    None,
    /// Large unsigned numbers wrap. None of those is used.
    Number(i64),
    Decimal(i64, i32),
    /// Texts are passed without reading them, because nothing here needs one.
    Text,
    Group(Fields<'t>),
    Sequence(Vec<Fields<'t>>),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fields<'t>(Vec<(&'t str, Value<'t>)>);

impl<'t> Fields<'t> {
    fn get(&self, name: &str) -> Option<&Value<'t>> {
        self.0.iter().find(|(n, _)| *n == name).map(|(_, value)| value)
    }

    pub fn number(&self, name: &str) -> Option<i64> {
        if let Some(Value::Number(n)) = self.get(name) { Some(*n) } else { None }
    }

    pub fn decimal(&self, name: &str) -> Option<Decimal> {
        let Some(Value::Decimal(digits, exponent)) = self.get(name) else { return None };
        if let Ok(places) = u32::try_from(-i64::from(*exponent)) {
            return Decimal::try_from_i128_with_scale((*digits).into(), places).ok();
        }
        let factor = 10i64.checked_pow(u32::try_from(*exponent).ok()?)?;
        Decimal::from(*digits).checked_mul(factor.into())
    }

    pub fn group(&self, name: &str) -> Option<&Fields<'t>> {
        if let Some(Value::Group(fields)) = self.get(name) { Some(fields) } else { None }
    }

    /// Empty when the message does not have it.
    pub fn sequence(&self, name: &str) -> &[Fields<'t>] {
        if let Some(Value::Sequence(entries)) = self.get(name) { entries } else { &[] }
    }
}

struct Input<'b> {
    packet: &'b [u8],
    at: usize,
}

impl Input<'_> {
    fn byte(&mut self) -> Result<u8, Damaged> {
        let byte = *self.packet.get(self.at).ok_or(Damaged)?;
        self.at += 1;
        Ok(byte)
    }

    fn unsigned(&mut self) -> Result<u64, Damaged> {
        let mut out = 0u64;
        loop {
            let byte = self.byte()?;
            out = out.checked_mul(128).ok_or(Damaged)? | u64::from(byte & 127);
            if byte & 128 != 0 {
                return Ok(out);
            }
        }
    }

    fn signed(&mut self) -> Result<i64, Damaged> {
        let mut byte = self.byte()?;
        let mut out = if byte & 64 != 0 { -1i64 } else { 0 };
        loop {
            out = out.checked_mul(128).ok_or(Damaged)? | i64::from(byte & 127);
            if byte & 128 != 0 {
                return Ok(out);
            }
            byte = self.byte()?;
        }
    }

    /// Where a number may be missing, zero says so and the numbers from zero on are one larger.
    fn unsigned_or_none(&mut self, optional: bool) -> Result<Option<u64>, Damaged> {
        let number = self.unsigned()?;
        Ok(if optional { number.checked_sub(1) } else { Some(number) })
    }

    fn signed_or_none(&mut self, optional: bool) -> Result<Option<i64>, Damaged> {
        let number = self.signed()?;
        Ok(match number {
            0 if optional => None,
            1.. if optional => Some(number - 1),
            _ => Some(number),
        })
    }

    /// Goes past a text and says whether there is one.
    fn text(&mut self, optional: bool) -> Result<bool, Damaged> {
        let first = self.byte()?;
        let mut byte = first;
        while byte & 128 == 0 {
            byte = self.byte()?;
        }
        Ok(!(optional && first == 128))
    }

    fn bytes(&mut self, optional: bool) -> Result<bool, Damaged> {
        let Some(length) = self.unsigned_or_none(optional)? else { return Ok(false) };
        let left = self.packet.len() - self.at;
        self.at += usize::try_from(length).ok().filter(|l| *l <= left).ok_or(Damaged)?;
        Ok(true)
    }
}

/// The bits in front of a message or a part of it. Those that are missing at the end are zero.
struct Bits {
    bits: u128,
    left: u32,
}

impl Bits {
    const NONE: Self = Self { bits: 0, left: 0 };

    fn read(from: &mut Input) -> Result<Self, Damaged> {
        let mut out = Self::NONE;
        loop {
            let byte = from.byte()?;
            // no kind of message has nearly so many fields
            if out.left > 119 {
                return Err(Damaged);
            }
            out.bits = out.bits << 7 | u128::from(byte & 127);
            out.left += 7;
            if byte & 128 != 0 {
                return Ok(out);
            }
        }
    }

    fn of(parts: &[Part], from: &mut Input) -> Result<Self, Damaged> {
        if have_bits(parts) { Self::read(from) } else { Ok(Self::NONE) }
    }

    fn next(&mut self) -> bool {
        if self.left == 0 {
            return false;
        }
        self.left -= 1;
        self.bits >> self.left & 1 == 1
    }
}

struct Unpacker<'t, 'b> {
    input: Input<'b>,
    /// The last value of each field.
    before: HashMap<&'t str, Value<'t>>,
}

/// Reads the message at `at` and moves `at` behind it. `None` for a message without content.
pub fn message<'t>(
    list: &'t Templates,
    packet: &[u8],
    at: &mut usize,
) -> Result<Option<(&'t str, Fields<'t>)>, Damaged> {
    let mut input = Input { packet, at: *at };
    let mut bits = Bits::read(&mut input)?;
    // MCX names the kind in every message, and no message refers to fields of the one before
    if !bits.next() {
        return Err(Damaged);
    }
    let number = input.unsigned()?;
    let Some(Template { name, parts }) = list.get(number) else {
        *at = input.at;
        return if number == FORGET { Ok(None) } else { Err(Damaged) };
    };
    let mut unpacker = Unpacker { input, before: HashMap::new() };
    let fields = unpacker.parts(parts, &mut bits)?;
    *at = unpacker.input.at;
    Ok(Some((name, fields)))
}

impl<'t> Unpacker<'t, '_> {
    fn parts(&mut self, parts: &'t [Part], bits: &mut Bits) -> Result<Fields<'t>, Damaged> {
        let mut out = Vec::with_capacity(parts.len());
        for part in parts {
            out.push(match part {
                Part::Field(field) => (field.name.as_str(), self.field(field, bits)?),
                Part::Group { name, optional, parts } => {
                    if *optional && !bits.next() {
                        (name.as_str(), Value::None)
                    } else {
                        let mut own = Bits::of(parts, &mut self.input)?;
                        (name.as_str(), Value::Group(self.parts(parts, &mut own)?))
                    }
                }
                Part::Sequence { name, length, parts } => {
                    let entries = match self.field(length, bits)? {
                        Value::Number(length) => self.entries(length, parts)?,
                        _ => Vec::new(),
                    };
                    (name.as_str(), Value::Sequence(entries))
                }
            });
        }
        Ok(Fields(out))
    }

    fn entries(&mut self, length: i64, parts: &'t [Part]) -> Result<Vec<Fields<'t>>, Damaged> {
        // an entry takes a byte at least, so a damaged length shows at once
        let left = self.input.packet.len() - self.input.at;
        let length = usize::try_from(length).ok().filter(|l| *l <= left).ok_or(Damaged)?;
        (0..length)
            .map(|_| {
                let mut bits = Bits::of(parts, &mut self.input)?;
                self.parts(parts, &mut bits)
            })
            .collect()
    }

    fn field(&mut self, field: &'t Field, bits: &mut Bits) -> Result<Value<'t>, Damaged> {
        let value = match field.operator {
            Operator::None => return self.written(field),
            Operator::Constant if field.optional && !bits.next() => return Ok(Value::None),
            Operator::Constant => return Ok(initial(field)),
            Operator::Default if bits.next() => return self.written(field),
            Operator::Default => return Ok(initial(field)),
            Operator::Copy | Operator::Increment if bits.next() => self.written(field)?,
            Operator::Copy => self.last(field),
            Operator::Increment => match self.last(field) {
                Value::Number(n) if self.before.contains_key(field.name.as_str()) => Value::Number(n.wrapping_add(1)),
                first => first,
            },
            Operator::Delta => match self.changed(field)? {
                Value::None => return Ok(Value::None),
                value => value,
            },
        };
        if value == Value::None && !field.optional {
            return Err(Damaged);
        }
        self.before.insert(&field.name, value.clone());
        Ok(value)
    }

    fn last(&self, field: &Field) -> Value<'t> {
        self.before.get(field.name.as_str()).cloned().unwrap_or_else(|| initial(field))
    }

    fn written(&mut self, field: &Field) -> Result<Value<'t>, Damaged> {
        let (from, optional) = (&mut self.input, field.optional);
        Ok(match field.kind {
            Kind::Unsigned => from.unsigned_or_none(optional)?.map_or(Value::None, |n| Value::Number(n as i64)),
            Kind::Signed => from.signed_or_none(optional)?.map_or(Value::None, Value::Number),
            Kind::Decimal => match from.signed_or_none(optional)? {
                Some(exponent) => Value::Decimal(from.signed()?, exponent.try_into().map_err(|_| Damaged)?),
                None => Value::None,
            },
            Kind::Text => {
                if from.text(optional)? {
                    Value::Text
                } else {
                    Value::None
                }
            }
            Kind::Bytes => {
                if from.bytes(optional)? {
                    Value::Text
                } else {
                    Value::None
                }
            }
        })
    }

    /// The value before plus the difference that is written.
    fn changed(&mut self, field: &Field) -> Result<Value<'t>, Damaged> {
        let before = self.last(field);
        let from = &mut self.input;
        let Some(first) = from.signed_or_none(field.optional)? else { return Ok(Value::None) };
        Ok(match (field.kind, before) {
            (Kind::Decimal, before) => {
                let (digits, exponent) = if let Value::Decimal(d, e) = before { (d, e) } else { (0, 0) };
                let exponent = i64::from(exponent).checked_add(first).and_then(|e| e.try_into().ok()).ok_or(Damaged)?;
                Value::Decimal(digits.wrapping_add(from.signed()?), exponent)
            }
            (_, Value::Number(n)) => Value::Number(n.wrapping_add(first)),
            _ => Value::Number(first),
        })
    }
}

fn initial<'t>(field: &Field) -> Value<'t> {
    match (field.initial, field.has_initial) {
        (Some(number), _) => Value::Number(number),
        (None, true) => Value::Text,
        (None, false) => Value::None,
    }
}
