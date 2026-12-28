//! Which exchange writes its packets in which way.

use std::path::PathBuf;

use kernel::Segment;

use crate::adapters::bse::BseReader;
use crate::adapters::mcx::{McxReader, Templates};
use crate::adapters::nse::{NseReader, Prices};
use crate::application::ports::{PacketFormats, PacketReader};

pub struct ExchangeFormats {
    mcx_list: PathBuf,
}

impl ExchangeFormats {
    /// `mcx_list` is the list of messages that MCX publishes. It is read again whenever its line is opened.
    pub fn new(mcx_list: PathBuf) -> Self {
        Self { mcx_list }
    }

    fn mcx(&self) -> Result<McxReader, String> {
        let file = self.mcx_list.display();
        let xml = std::fs::read_to_string(&self.mcx_list)
            .map_err(|e| format!("MCX's list of messages cannot be read, {file}: {e}"))?;
        let list = Templates::read(&xml).map_err(|e| format!("MCX's list of messages is not usable, {file}: {e}"))?;
        Ok(McxReader::new(list))
    }
}

impl PacketFormats for ExchangeFormats {
    fn reader(&self, segment: Segment) -> Result<Box<dyn PacketReader>, String> {
        Ok(match segment {
            Segment::NseCash => Box::new(NseReader::new(Prices::Cash)),
            Segment::NseFo => Box::new(NseReader::new(Prices::Fo)),
            Segment::NseCurrency => Box::new(NseReader::new(Prices::Currency)),
            Segment::BseCash | Segment::BseFo => Box::new(BseReader::new(segment)),
            Segment::Mcx => Box::new(self.mcx()?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_its_list_only_mcx_fails_and_names_the_file() {
        let formats = ExchangeFormats::new("/nowhere/list.xml".into());
        for segment in Segment::ALL {
            match formats.reader(segment) {
                Ok(_) => assert_ne!(segment, Segment::Mcx),
                Err(e) => assert!(segment == Segment::Mcx && e.contains("/nowhere/list.xml"), "{segment}: {e}"),
            }
        }
    }
}
