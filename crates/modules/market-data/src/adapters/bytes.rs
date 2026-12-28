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

/// Reads one number after the other, for messages whose fields have no fixed places.
pub struct Cursor<'a> {
    message: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(message: &'a [u8], at: usize) -> Self {
        Self { message, at }
    }

    pub fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let bytes = at(self.message, self.at)?;
        self.at += N;
        Some(bytes)
    }

    pub fn text(&mut self, width: usize) -> Option<String> {
        let text = text_at(self.message, self.at, width)?;
        self.at += width;
        Some(text)
    }

    pub fn skip(&mut self, bytes: usize) -> Option<()> {
        self.at = self.at.checked_add(bytes).filter(|at| *at <= self.message.len())?;
        Some(())
    }

    pub fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_be_bytes)
    }

    pub fn u64(&mut self) -> Option<u64> {
        self.take().map(u64::from_be_bytes)
    }

    pub fn i16(&mut self) -> Option<i16> {
        self.take().map(i16::from_be_bytes)
    }

    pub fn next_is(&self, number: i16) -> bool {
        i16_at(self.message, self.at) == Some(number)
    }
}
