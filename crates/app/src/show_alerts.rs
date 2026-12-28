//! The command that lists the alerts of a day.

use std::process::ExitCode;

use anyhow::{Context, Result, ensure};
use jiff::Timestamp;
use jiff::civil::Date;
use kernel::{State, ist};
use limits::{StoredAlert, read_alerts};
use platform::db;
use reference::in_words;

use crate::day;
use crate::settings::Installation;
use crate::table::in_columns;

pub async fn print(site: &Installation, day: Option<Date>) -> Result<ExitCode> {
    let login = db::app_login(&site.database_host, &site.paths.secret("db_app_password"))?;
    let pool = db::pool(&login, 1);
    let check = db::check(&pool).await;
    ensure!(check.state == State::Ok, "the database {}", check.detail);
    let mut db = pool.acquire().await.context("connecting to the database")?;
    let day = day::or_newest(day, &mut db).await?;
    print!("{}", text(day, read_alerts(&mut db, day).await?));
    Ok(ExitCode::SUCCESS)
}

/// The open ones stand first.
fn text(day: Date, alerts: Vec<StoredAlert>) -> String {
    let (open, ended): (Vec<_>, Vec<_>) = alerts.into_iter().partition(|a| a.alert.ended_at.is_none());
    let mut out = format!("{}\n", in_words(day));
    if open.is_empty() {
        out += "\nNo alert is open.\n";
    } else {
        out += &format!("\nOpen\n{}", table(open));
    }
    if !ended.is_empty() {
        out += &format!("\nEnded\n{}", table(ended));
    }
    out
}

fn table(alerts: Vec<StoredAlert>) -> String {
    let time = |t: Timestamp| ist::from_utc(t).strftime("%H:%M:%S").to_string();
    let rows = alerts.into_iter().map(|a| {
        let seen = a.acknowledged.map(|seen| format!("{} {}", time(seen.at), seen.by));
        let alert = a.alert;
        [
            time(alert.raised_at),
            alert.ended_at.map(time).unwrap_or_default(),
            alert.subject.who.to_string(),
            alert.severity.code().into(),
            alert.message,
            seen.unwrap_or_default(),
        ]
    });
    in_columns(["Since", "Until", "Client", "Kind", "What", "Seen by"], &[0, 1, 2, 3, 4, 5], rows)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use limits::{About, Acknowledgement, Alert, Limited, Reason, Severity, Subject};

    use super::*;

    #[test]
    fn open_alerts_stand_first_and_times_are_in_india() {
        let day = date(2026, 12, 29);
        let alert = |number, ended_at| Alert {
            number,
            subject: Subject { who: "C1".into(), reason: Reason::Limit(Limited::Loss), about: About::Everything },
            severity: Severity::Breach,
            message: "loss 12 % of the funds".into(),
            raised_at: ist::at(day, 9, 20),
            breached_at: None,
            ended_at,
        };
        let seen = Acknowledgement { at: ist::at(day, 9, 30), by: "somebody".into(), comment: String::new() };
        let ended = StoredAlert { alert: alert(1, Some(ist::at(day, 10, 0))), acknowledged: None };
        let open = StoredAlert { alert: alert(2, None), acknowledged: Some(seen) };
        let expected = "29 Dec 2026

Open
Since     Until  Client  Kind    What                    Seen by
09:20:00         C1      breach  loss 12 % of the funds  09:30:00 somebody

Ended
Since     Until     Client  Kind    What                    Seen by
09:20:00  10:00:00  C1      breach  loss 12 % of the funds
";
        assert_eq!(text(day, vec![ended, open]), expected);
        assert_eq!(text(day, vec![]), "29 Dec 2026\n\nNo alert is open.\n");
    }
}
