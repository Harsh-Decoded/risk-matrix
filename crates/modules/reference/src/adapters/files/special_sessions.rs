//! The desk's list of trading sessions on days that would be closed, or at other hours than usual.

use jiff::civil::Time;

use super::table::Table;
use super::{FileProblem, Lines, Refusal, bad};
use crate::domain::calendar::SpecialSession;

pub fn special_sessions(bytes: &[u8]) -> Result<Lines<SpecialSession>, FileProblem> {
    let t = Table::by_hand(bytes)?;
    let (segment, date) = (t.column("segment")?, t.column("date")?);
    let (open, close, occasion) = (t.column("open")?, t.column("close")?, t.optional("occasion"));
    let mut lines = t.read(|row| {
        let Ok(segment) = row.need(segment, "the segment")?.to_uppercase().parse() else {
            return bad("the segment is not one of NSECM, NSEFO, NSECD, BSECM, BSEFO, MCX");
        };
        let date = row.date(date, "the date")?;
        let (open, close) =
            (time(row.need(open, "the time it opens")?)?, time(row.need(close, "the time it closes")?)?);
        if close <= open {
            return bad("it closes before it opens");
        }
        let occasion = row.text(occasion).unwrap_or("special session").to_string();
        Ok(SpecialSession { segment, date, open, close, occasion })
    });
    lines.refuse_repeats("the segment has another session on this day", |s| Some((s.segment, s.date)));
    Ok(lines)
}

/// Such as 18:00.
fn time(text: &str) -> Result<Time, Refusal> {
    Time::strptime("%H:%M", text).map_err(|_| Refusal::Bad("a time is not written like 18:00".into()))
}

#[cfg(test)]
mod tests {
    use jiff::civil::{date, time};
    use kernel::Segment;

    use super::*;

    #[test]
    fn a_session_has_its_own_hours() {
        let text = "segment,date,open,close,occasion\n\
                    NSEFO,08-11-2026,18:00,19:00,Diwali\n\
                    NSEFO,08-11-2026,20:00,21:00,twice\n\
                    MCX,08-11-2026,19:00,18:00,backwards\n\
                    MCX,08-11-2026,6 pm,18:00,unclear\n\
                    NSECM,2027-02-06,9:15,15:30,\n";
        let lines = special_sessions(text.as_bytes()).unwrap();
        assert_eq!((lines.good.len(), lines.bad.total()), (2, 3));
        let diwali = SpecialSession {
            segment: Segment::NseFo,
            date: date(2026, 11, 8),
            open: time(18, 0, 0, 0),
            close: time(19, 0, 0, 0),
            occasion: "Diwali".into(),
        };
        assert_eq!(lines.good[0], diwali);
        assert_eq!((lines.good[1].open, &lines.good[1].occasion[..]), (time(9, 15, 0, 0), "special session"));
    }

    #[test]
    fn the_template_for_the_desk_can_be_loaded() {
        let template =
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/templates/special-sessions.csv"));
        let lines = special_sessions(template).unwrap();
        assert_eq!((lines.good.len(), lines.bad.total()), (3, 0));
    }
}
