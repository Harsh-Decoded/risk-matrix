//! Numbers at fixed places of a message, the high byte first, as NSE and BSE send them. `None` means that the message
//! ends too early.

pub fn at<const N: usize>(message: &[u8], from: usize) -> Option<[u8; N]> {
    message.get(from..from.checked_add(N)?)?.try_into().ok()
}

pub fn u16_at(message: &[u8], from: usize) -> Option<u16> {
    at(message, from).map(u16::from_be_bytes)
}

pub fn i16_at(message: &[u8], from: usize) -> Option<i16> {
    at(message, from).map(i16::from_be_bytes)
}

pub fn i32_at(message: &[u8], from: usize) -> Option<i32> {
    at(message, from).map(i32::from_be_bytes)
}

/// Text of a fixed width without the blanks and zeros that fill it up.
pub fn text_at(message: &[u8], from: usize, width: usize) -> Option<String> {
    let text: String = message.get(from..from.checked_add(width)?)?.iter().map(|b| char::from(*b)).collect();
    Some(text.trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string())
}
