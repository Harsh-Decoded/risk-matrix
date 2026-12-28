//! Unpacks LZO1Z, in which NSE packs its messages. Written from a description of the format and not from the LZO
//! library, whose licence does not allow it here.
//!
//! A stream is a row of instructions. Each one copies bytes that follow it, or repeats bytes that came out before. An
//! instruction below 16 means different things after copied bytes and after repeated ones.

/// More than any packet of NSE holds.
const LARGEST: usize = 64 * 1024;
/// Added to the distance of a short repeat right after a run of copied bytes.
const BEYOND_NEAR: usize = 0x700;
/// Added to the distance of a far repeat.
const FAR: usize = 0x4000;

/// The stream is damaged.
#[derive(Debug, PartialEq, Eq)]
pub struct Damaged;

struct Unpacker<'a> {
    packed: &'a [u8],
    at: usize,
    out: &'a mut Vec<u8>,
}

enum Next {
    /// Nothing is known about what comes next.
    Any,
    /// A run of copied bytes has just ended, so a repeat must follow.
    AfterRun,
    Repeat(usize),
}

impl Unpacker<'_> {
    fn byte(&mut self) -> Result<usize, Damaged> {
        let byte = *self.packed.get(self.at).ok_or(Damaged)?;
        self.at += 1;
        Ok(byte.into())
    }

    /// Lengths that do not fit into the instruction: every zero adds 255, the first other byte ends it.
    fn long(&mut self, start: usize) -> Result<usize, Damaged> {
        let mut length = start;
        loop {
            match self.byte()? {
                0 => length += 255,
                last => return Ok(length + last),
            }
            if length > LARGEST {
                return Err(Damaged);
            }
        }
    }

    fn copy(&mut self, length: usize) -> Result<(), Damaged> {
        let bytes = self.packed.get(self.at..self.at + length).ok_or(Damaged)?;
        self.room(length)?;
        self.out.extend_from_slice(bytes);
        self.at += length;
        Ok(())
    }

    /// The repeated bytes may include ones that this repeat has just written.
    fn repeat(&mut self, distance: usize, length: usize) -> Result<(), Damaged> {
        let start = self.out.len().checked_sub(distance).filter(|_| distance > 0).ok_or(Damaged)?;
        self.room(length)?;
        for from in start..start + length {
            self.out.push(self.out[from]);
        }
        Ok(())
    }

    fn room(&self, length: usize) -> Result<(), Damaged> {
        if self.out.len() + length > LARGEST { Err(Damaged) } else { Ok(()) }
    }

    /// Up to three bytes follow a repeat; their number stands in the lowest bits of the last byte read.
    fn rest(&mut self) -> Result<Next, Damaged> {
        match self.packed[self.at - 1] & 3 {
            0 => Ok(Next::Any),
            few => {
                self.copy(few.into())?;
                Ok(Next::Repeat(self.byte()?))
            }
        }
    }

    fn run(&mut self) -> Result<(), Damaged> {
        let mut last_distance = 0;
        let mut next = Next::Any;
        if self.packed.first().is_some_and(|b| *b > 17) {
            let length = self.byte()? - 17;
            self.copy(length)?;
            next = if length < 4 { Next::Repeat(self.byte()?) } else { Next::AfterRun };
        }
        loop {
            let after_run = matches!(next, Next::AfterRun);
            let code = match next {
                Next::Repeat(code) => code,
                Next::Any | Next::AfterRun => self.byte()?,
            };
            if code < 16 && matches!(next, Next::Any) {
                let length = if code == 0 { self.long(15)? } else { code };
                self.copy(length + 3)?;
                next = Next::AfterRun;
                continue;
            }
            let (distance, length) = match code {
                64.. if code & 0x1f >= 0x1c => (last_distance, (code >> 5) + 1),
                64.. => (1 + ((code & 0x1f) << 6) + (self.byte()? >> 2), (code >> 5) + 1),
                32..64 => {
                    let length = if code & 31 == 0 { self.long(31)? } else { code & 31 };
                    (1 + (self.byte()? << 6) + (self.byte()? >> 2), length + 2)
                }
                16..32 => {
                    let length = if code & 7 == 0 { self.long(7)? } else { code & 7 };
                    let distance = ((code & 8) << 11) + (self.byte()? << 6) + (self.byte()? >> 2);
                    if distance == 0 {
                        return Ok(());
                    }
                    (distance + FAR, length + 2)
                }
                _ if after_run => (1 + BEYOND_NEAR + (code << 6) + (self.byte()? >> 2), 3),
                _ => (1 + (code << 6) + (self.byte()? >> 2), 2),
            };
            last_distance = distance;
            self.repeat(distance, length)?;
            next = self.rest()?;
        }
    }
}

/// Replaces what is in `out`. After damage, `out` holds nothing that can be used.
pub fn unpack(packed: &[u8], out: &mut Vec<u8>) -> Result<(), Damaged> {
    out.clear();
    Unpacker { packed, at: 0, out }.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unpacked(packed: &[u8]) -> Result<Vec<u8>, Damaged> {
        let mut out = vec![1, 2, 3];
        unpack(packed, &mut out).map(|()| out)
    }

    #[test]
    fn copied_bytes_come_out_unchanged() {
        assert_eq!(unpacked(&[22, b'H', b'E', b'L', b'L', b'O', 0x11, 0, 0]).unwrap(), b"HELLO");
    }

    /// Packed with the original LZO library, from made-up bytes with repeats over many distances.
    #[test]
    fn a_stream_of_the_original_library_unpacks() {
        let packed = include_bytes!("../../../tests/data/packed.lzo1z");
        assert!(unpacked(packed).unwrap() == include_bytes!("../../../tests/data/unpacked.bin"));
    }

    #[test]
    fn a_long_repeat_copies_what_it_has_just_written() {
        // 4 bytes, then 300 bytes from 2 before: 31 + 255 + 12 + 2
        let packed = [21, b'a', b'b', b'c', b'd', 32, 0, 12, 0, 4, 0x11, 0, 0];
        assert_eq!(unpacked(&packed).unwrap(), [b"ab".to_vec(), b"cd".repeat(151)].concat());
    }

    #[test]
    fn a_far_repeat_reaches_back_more_than_16_kilobytes() {
        let bytes: Vec<u8> = (0..20_000u32).map(|n| (n * n / 7) as u8).collect();
        let mut packed = vec![0];
        let more = bytes.len() - 3 - 15;
        packed.extend(vec![0; (more - 1) / 255]);
        packed.push(((more - 1) % 255 + 1) as u8);
        packed.extend(&bytes);
        // 5 bytes from 18,000 before
        let distance = 18_000 - FAR;
        packed.extend([16 + 3, (distance >> 6) as u8, ((distance & 63) << 2) as u8, 0x11, 0, 0]);
        let out = unpacked(&packed).unwrap();
        assert_eq!(out[20_000..], bytes[2_000..2_005]);
    }

    #[test]
    fn damaged_streams_are_refused() {
        assert_eq!(unpacked(&[]), Err(Damaged));
        assert_eq!(unpacked(&[0xff, 1, 2]), Err(Damaged), "more bytes promised than there are");
        assert_eq!(unpacked(&[22, 1, 2, 3, 4, 5, 0x40]), Err(Damaged), "ends inside an instruction");
        assert_eq!(unpacked(&[0x11, 4, 0]), Err(Damaged), "repeats bytes from before the start");
        assert_eq!(unpacked(&[&[21, 1, 2, 3, 4, 32][..], &[0; 300], &[1, 0, 4]].concat()), Err(Damaged), "endless");
    }
}
