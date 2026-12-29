//! How much of an index one tax number may hold in options: what the exchanges allow, and less when the desk says so.

use reference::{Fault, fault};
use rust_decimal::{Decimal, dec};

use crate::domain::limit::Scope;
use crate::domain::limit_line::{Fields, LARGEST};
use crate::domain::words::CRORE;

/// What is limited. An option counts for the long side when it gains with the index: calls bought and puts sold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IndexSide {
    /// The long side less the short side, whichever is more.
    Net,
    Long,
    Short,
}

impl IndexSide {
    pub const ALL: [Self; 3] = [Self::Net, Self::Long, Self::Short];

    pub fn code(self) -> &'static str {
        match self {
            Self::Net => "net",
            Self::Long => "long",
            Self::Short => "short",
        }
    }
}

/// Which look at a position a limit is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IndexLook {
    DuringTheDay,
    EndOfDay,
}

/// A figure that the desk can set.
pub struct IndexFigure {
    /// The field of a line that sets it.
    pub field: &'static str,
    /// For the desk.
    pub name: &'static str,
    look: IndexLook,
    /// Otherwise it is for the long and for the short side, each by itself.
    is_net: bool,
    /// What the exchanges allow, in crore.
    pub most: Decimal,
}

/// In the order of [`IndexLimitLine::crores`].
pub const FIGURES: [IndexFigure; 4] = {
    use IndexLook::{DuringTheDay, EndOfDay};
    [
        IndexFigure { field: "net_crore", name: "Net", look: DuringTheDay, is_net: true, most: dec!(5_000) },
        IndexFigure {
            field: "gross_crore",
            name: "Long and short side",
            look: DuringTheDay,
            is_net: false,
            most: dec!(10_000),
        },
        IndexFigure {
            field: "end_of_day_net_crore",
            name: "Net at the end of the day",
            look: EndOfDay,
            is_net: true,
            most: dec!(1_500),
        },
        IndexFigure {
            field: "end_of_day_gross_crore",
            name: "Long and short side at the end of the day",
            look: EndOfDay,
            is_net: false,
            most: dec!(10_000),
        },
    ]
};

/// Lower limits that the desk sets for one client, one broker account or everyone, in one index or in all of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexLimitLine {
    pub scope: Scope,
    /// Its symbol. `None` for all of them.
    pub index: Option<String>,
    /// Net and gross during the day, then net and gross at its end. `None` where the desk sets nothing. Gross is for
    /// the long and for the short side, each by itself.
    pub crores: [Option<Decimal>; 4],
}

impl IndexLimitLine {
    /// The fields that hold the limits, in the order of `crores`.
    pub const FIELDS: [&'static str; 4] = [FIGURES[0].field, FIGURES[1].field, FIGURES[2].field, FIGURES[3].field];

    pub fn read<'a>(field: impl Fn(&str) -> Option<&'a str>) -> Result<Self, Fault> {
        let fields = Fields(field);
        let mut crores = [None; 4];
        for (crore, IndexFigure { field, most, .. }) in crores.iter_mut().zip(&FIGURES) {
            *crore = fields.number(field, LARGEST)?;
            if crore.is_some_and(|c| c > *most) {
                return fault(field, format!("it is more than the {most} that the exchanges allow"));
            }
        }
        if crores.iter().all(Option::is_none) {
            return fault(Self::FIELDS[0], "the line sets no limit");
        }
        Ok(Self { scope: fields.scope()?, index: fields.text("index").map(str::to_uppercase), crores })
    }
}

/// All lines of the desk.
#[derive(Debug, Clone, Default)]
pub struct IndexLimits(pub Vec<IndexLimitLine>);

impl IndexLimits {
    /// In rupees. The closest line that sets the figure counts: that of the holder before one for everyone, and then
    /// that of the index before one for all of them. Without any it is what the exchanges allow.
    pub fn of(&self, holder: &Scope, index: &str, side: IndexSide, look: IndexLook) -> Decimal {
        let is_wanted = |f: &IndexFigure| f.look == look && f.is_net == (side == IndexSide::Net);
        let at = FIGURES.iter().position(is_wanted).expect("every look has a net and a gross limit");
        let lines = [(holder, Some(index)), (holder, None), (&Scope::Everyone, Some(index)), (&Scope::Everyone, None)];
        let set = lines.into_iter().find_map(|(scope, index)| {
            let line =
                self.0.iter().find(|l| l.scope == *scope && l.index.as_deref() == index && l.crores[at].is_some());
            line.and_then(|l| l.crores[at])
        });
        set.unwrap_or(FIGURES[at].most) * CRORE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(fields: &[(&str, &'static str)]) -> Result<IndexLimitLine, Fault> {
        IndexLimitLine::read(|name| fields.iter().find(|(field, _)| *field == name).map(|(_, text)| *text))
    }

    fn crore(limits: &IndexLimits, who: &str, index: &str, side: IndexSide, look: IndexLook) -> Decimal {
        limits.of(&Scope::Client(who.into()), index, side, look) / CRORE
    }

    #[test]
    fn r25_without_a_line_of_the_desk_the_limits_of_the_exchanges_count() {
        use IndexLook::{DuringTheDay, EndOfDay};
        let of = |side, look| crore(&IndexLimits::default(), "C1", "NIFTY", side, look);
        assert_eq!(IndexSide::ALL.map(|side| of(side, DuringTheDay)), [dec!(5000), dec!(10000), dec!(10000)]);
        assert_eq!(IndexSide::ALL.map(|side| of(side, EndOfDay)), [dec!(1500), dec!(10000), dec!(10000)]);
    }

    #[test]
    fn r25_the_closest_line_that_sets_a_figure_counts() {
        let lines = [
            read(&[("net_crore", "4000"), ("gross_crore", "8000")]),
            read(&[("index", "nifty"), ("net_crore", "3000")]),
            read(&[("client", "c1"), ("net_crore", "2000")]),
            read(&[("client", "C1"), ("index", "NIFTY"), ("end_of_day_net_crore", "0.5")]),
        ];
        let limits = IndexLimits(lines.into_iter().collect::<Result<_, _>>().unwrap());
        let net = |who, index| crore(&limits, who, index, IndexSide::Net, IndexLook::DuringTheDay);
        assert_eq!([net("C1", "NIFTY"), net("C2", "NIFTY"), net("C2", "SENSEX")], [dec!(2000), dec!(3000), dec!(4000)]);
        assert_eq!(crore(&limits, "C1", "NIFTY", IndexSide::Short, IndexLook::DuringTheDay), dec!(8000));
        assert_eq!(crore(&limits, "C1", "NIFTY", IndexSide::Net, IndexLook::EndOfDay), dec!(0.5));
        assert_eq!(crore(&limits, "C1", "SENSEX", IndexSide::Net, IndexLook::EndOfDay), dec!(1500));
    }

    #[test]
    fn r25_the_desk_cannot_allow_more_than_the_exchanges() {
        let of = |field, text| read(&[(field, text)]).map_err(|f| (f.field, f.reason));
        let (field, reason) = of("net_crore", "5001").unwrap_err();
        assert_eq!((field, reason.as_str()), ("net_crore", "it is more than the 5000 that the exchanges allow"));
        assert!(of("end_of_day_net_crore", "1600").is_err() && of("end_of_day_gross_crore", "10000").is_ok());
        assert_eq!(of("gross_crore", "-1").unwrap_err().1, "it is below zero");
        assert_eq!(of("gross_crore", "many").unwrap_err().1, "it is not a number");
        assert_eq!(of("index", "NIFTY").unwrap_err().1, "the line sets no limit");
    }
}
