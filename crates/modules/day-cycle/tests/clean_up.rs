//! What the clean-up of the night takes from every table, and what it must leave. `scripts/check.sh` starts a PostgreSQL
//! and runs these too.

mod made_up;

use day_cycle::{Automatic, Folders};
use jiff::SignedDuration;
use jiff::civil::{Date, date};
use kernel::ist;
use made_up::Files;
use sqlx::{AssertSqlSafe, PgConnection, PgPool};

const TODAY: Date = date(2027, 3, 31);
/// The day before and the first day of the last ninety, then the same of the last thirty.
const DAYS: [&str; 4] = ["2026-12-30", "2026-12-31", "2027-02-28", "2027-03-01"];

/// These go after thirty days.
const LINES_WITHOUT_A_TRADE: &str = "trades.left_out";
/// These go after ninety. Of the margin files, one of each day stays.
const OLD: [&str; 6] = [
    "day_cycle.day_report",
    "day_cycle.input_file",
    "day_cycle.request",
    "limits.delta_open_interest",
    "positions.opening_left_out",
    "reference.index_close",
];

const ONCE: &str = "
    INSERT INTO reference.underlying (id, kind, symbol) VALUES (1, 'index', 'NIFTY');
    INSERT INTO reference.client (id, code, name, status, pan) VALUES (1, 'C1', 'Client', 'open', 'AAAPA0001A');
";

/// One row in every table that has a day. `$DAY` is the day, and `$N` its number.
const OF_A_DAY: &str = "
    INSERT INTO reference.contract (id, segment, kind, underlying_id, symbol, expiry)
        VALUES ($N, 'NSEFO', 'future', 1, 'NIFTY', '$DAY');
    INSERT INTO reference.contract_version (contract_id, segment, first_day, last_day, token, lot_size, multiplier, units)
        VALUES ($N, 'NSEFO', '$DAY', '$DAY', $N, 65, 1, 1);
    INSERT INTO reference.contract_change (date, contract_id, became_id, lot_before, lot_after, lowered)
        VALUES ('$DAY', $N, $N, 1, 2, 0);
    INSERT INTO reference.trading_day (segment, date, state) VALUES ('NSEFO', '$DAY', 'ready');
    INSERT INTO reference.market_calendar (segment, date, closure, occasion) VALUES ('MCX', '$DAY', 'full', 'Holiday');
    INSERT INTO reference.special_session (segment, date, opens, closes, occasion)
        VALUES ('NSECM', '$DAY', '10:00', '11:00', 'Session');
    INSERT INTO reference.daily_close (trade_date, contract_id, close) VALUES ('$DAY', $N, 100);
    INSERT INTO reference.index_close (trade_date, exchange, name, close) VALUES ('$DAY', 'NSE', 'NIFTY', 100);
    INSERT INTO reference.client_funds (trading_day, client_id, ledger, ad_hoc) VALUES ('$DAY', 1, 100, 0);
    INSERT INTO reference.ad_hoc_funds (trading_day, client_id, amount) VALUES ('$DAY', 1, 100);
    INSERT INTO reference.company_action (ex_date, symbol, purpose) VALUES ('$DAY', 'ACME', 'Bonus 1:1');
    INSERT INTO trades.source_file (id, source, trading_day, file_name, settings_hash, read_bytes, read_lines, start_hash, end_hash)
        VALUES ($N, 'desk', '$DAY', 'trades.txt', '', 10, 2, '', '');
    INSERT INTO trades.source (name, segment, trading_day) VALUES ('desk $N', 'NSEFO', '$DAY');
    INSERT INTO trades.trade (file_id, line, trading_day, contract_id, trade_id, side, quantity, price, standing, change_number)
        VALUES ($N, 1, '$DAY', $N, 'C1', 'buy', 65, 100, 'counts', $N);
    INSERT INTO trades.left_out (file_id, line, text, reason) VALUES ($N, 2, 'x', 'no such contract');
    INSERT INTO positions.opening (trading_day) VALUES ('$DAY');
    INSERT INTO positions.opening_line (trading_day, client, contract_id, quantity, cost) VALUES ('$DAY', 'C1', $N, 65, 100);
    INSERT INTO positions.opening_booked (trading_day, client, contract, amount) VALUES ('$DAY', 'C1', 'NIFTY', 100);
    INSERT INTO positions.opening_left_out (trading_day, line, client, contract, reason)
        VALUES ('$DAY', 1, 'C1', 'NOBODY', 'no such contract');
    INSERT INTO positions.closing (trading_day, segment, made_from) VALUES ('$DAY', 'NSEFO', '');
    INSERT INTO positions.closing_line (trading_day, segment, client, contract_id, quantity, bought, sold, paid)
        VALUES ('$DAY', 'NSEFO', 'C1', $N, 65, 65, 0, 100);
    INSERT INTO positions.client_day (trading_day, segment, client, day_mtm, trades_mtm, month_mtm, is_complete)
        VALUES ('$DAY', 'NSEFO', 'C1', 1, 1, 1, true);
    INSERT INTO margin.day_file (kind, made_on, edition, file_name, content_hash)
        VALUES ('span NSEFO', '$DAY', 1, 'first', 'first $N'), ('span NSEFO', '$DAY', 2, 'last', 'last $N'),
               ('exposure of shares', '$DAY', 1, 'rates', 'rates $N');
    INSERT INTO margin.peak (trading_day, client, segment, margin, reached_at, is_complete)
        VALUES ('$DAY', 'C1', 'NSEFO', 100, '$DAY', true);
    INSERT INTO margin.sample (trading_day, number, kind, planned_for) VALUES ('$DAY', 1, 'random', '$DAY');
    INSERT INTO margin.sample_margin (trading_day, number, client, segment, span, exposure, additional, tender, cash,
                                      delivery, is_complete, was_open)
        VALUES ('$DAY', 1, 'C1', 'NSEFO', 1, 1, 1, 1, 1, 1, true, true);
    INSERT INTO limits.alert (number, trading_day, reason, who, about, severity, message, raised_at)
        VALUES ($N, '$DAY', 'loss', 'C1', '', 'breach', 'x', '$DAY');
    INSERT INTO limits.ban_list (trading_day, symbols) VALUES ('$DAY', '{ACME}');
    INSERT INTO limits.ban_base (trading_day, symbol, clients, contracts, quantities)
        VALUES ('$DAY', 'ACME', '{C1}', '{1}', '{65}');
    INSERT INTO limits.open_interest (trading_day, symbol, quantity, market_wide_limit) VALUES ('$DAY', 'ACME', 1, 1);
    INSERT INTO limits.delta_open_interest (trading_day, member, trade_id, symbol, quantity)
        VALUES ('$DAY', 'clearing', 'C1', 'ACME', 1);
    INSERT INTO limits.volatility (trading_day, symbol, per_year) VALUES ('$DAY', 'NIFTY', 0.1);
    INSERT INTO day_cycle.input_file (trading_day, input, file_name, content_hash, result, lines, loaded, remarks)
        VALUES ('$DAY', 'funds', 'funds.csv', '', 'loaded', 1, 1, '{}');
    INSERT INTO day_cycle.day_report (trading_day, report) VALUES ('$DAY', '{}');
    INSERT INTO day_cycle.request (trading_day, wish, started_at, ended_at, answer, created_at)
        VALUES ('$DAY', 'load', '$DAY', '$DAY', 'loaded', '$DAY');
    INSERT INTO day_cycle.run (job, trading_day, started_at, ended_at, result, summary)
        VALUES ('load', '$DAY', '$DAY', '$DAY', 'fine', '');
    INSERT INTO access.audit_entry (action, subject, created_at) VALUES ('limit.changed', '$DAY', '$DAY');
";

/// Every table that has a day, with the name of its column. A new table is among them by itself.
async fn tables(db: &mut PgConnection) -> Vec<(String, String)> {
    let sql = "SELECT DISTINCT ON (1) t.table_schema || '.' || t.table_name, c.column_name::text
               FROM information_schema.tables t JOIN information_schema.columns c USING (table_schema, table_name)
               WHERE t.table_schema IN ('access', 'day_cycle', 'limits', 'margin', 'positions', 'reference', 'trades')
                     AND c.data_type = 'date'
               ORDER BY 1, c.ordinal_position";
    sqlx::query_as(sql).fetch_all(db).await.unwrap()
}

/// How many rows of each of the days are in a table.
async fn rows(db: &mut PgConnection, table: &str, day: &str) -> Vec<i64> {
    let sql = format!(
        "SELECT count(t.*) FROM unnest('{{{}}}'::date[]) WITH ORDINALITY AS d (day, n) LEFT JOIN {table} t ON t.{day} = d.day
         GROUP BY n ORDER BY n",
        DAYS.join(",")
    );
    sqlx::query_scalar(AssertSqlSafe(sql)).fetch_all(db).await.unwrap()
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r28_r29_the_clean_up_takes_what_the_rules_name_and_nothing_else(pool: PgPool) {
    let mut db = pool.acquire().await.unwrap();
    sqlx::raw_sql(ONCE).execute(&mut *db).await.unwrap();
    for (n, day) in (1..).zip(DAYS) {
        let sql = OF_A_DAY.replace("$DAY", day).replace("$N", &format!("{n}"));
        sqlx::raw_sql(AssertSqlSafe(sql)).execute(&mut *db).await.unwrap();
    }
    // the lines of an order file have no day of their own
    let mut all = tables(&mut db).await;
    let lines = "(SELECT f.trading_day, l.line FROM trades.left_out l JOIN trades.source_file f ON f.id = l.file_id)";
    all.push((LINES_WITHOUT_A_TRADE.into(), "trading_day".into()));
    all.push(("access.audit_entry".into(), "created_at::date".into()));
    let from = |table: &str| if table == LINES_WITHOUT_A_TRADE { lines.to_string() } else { table.to_string() };
    for (table, day) in &all {
        let rows = rows(&mut db, &from(table), day).await;
        assert!(rows.iter().all(|n| *n > 0), "{table} needs a row for each day: {rows:?}");
    }

    let files = Files::new();
    let of = |name: &str| files.0.join(name);
    let folders = Folders {
        days: files.0.clone(),
        downloads: of("downloads"),
        margin_files: of("kept"),
        opening: of("opening-file.txt"),
    };
    let mut automatic = Automatic::new(folders);
    for seconds in [0, 10, 65] {
        let now = ist::at(TODAY, 2, 0) + SignedDuration::from_secs(seconds);
        let checks = automatic.step(&mut db, now).await.unwrap();
        assert!(checks.iter().all(|c| c.name != "Clean-up"), "{checks:?}");
    }

    for (table, day) in &all {
        let expected = match table.as_str() {
            LINES_WITHOUT_A_TRADE => [0, 0, 0, 1],
            "margin.day_file" => [1, 3, 3, 3],
            of if OLD.contains(&of) => [0, 1, 1, 1],
            _ => [1; 4],
        };
        assert_eq!(rows(&mut db, &from(table), day).await, expected, "{table}");
    }
    let last: String = sqlx::query_scalar("SELECT file_name FROM margin.day_file WHERE made_on = '2026-12-30'")
        .fetch_one(&mut *db)
        .await
        .unwrap();
    assert_eq!(last, "last", "the SPAN file by which the day ended");
}
