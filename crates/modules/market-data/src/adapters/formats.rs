//! Which exchange writes its packets in which way.

use kernel::Segment;

use crate::adapters::nse::{NseReader, Prices};
use crate::application::ports::{PacketFormats, PacketReader};
use crate::domain::news::Reading;

pub struct ExchangeFormats;

impl PacketFormats for ExchangeFormats {
    fn reader(&self, segment: Segment) -> Result<Box<dyn PacketReader>, String> {
        let nse = |prices| Ok(Box::new(NseReader::new(prices)) as Box<dyn PacketReader>);
        match segment {
            Segment::NseCash => nse(Prices::Cash),
            Segment::NseFo => nse(Prices::Fo),
            Segment::NseCurrency => nse(Prices::Currency),
            Segment::BseCash | Segment::BseFo | Segment::Mcx => Ok(Box::new(NotReadYet)),
        }
    }
}

/// Packets of these segments are only counted so far.
struct NotReadYet;

impl PacketReader for NotReadYet {
    fn read(&mut self, _: &[u8], out: &mut Reading) {
        out.unused += 1;
    }
}
