pub mod audit;
pub mod saved;
pub mod secrets;
pub mod sessions;
pub mod users;

use jiff::Timestamp;

/// A moment as the database gives it: millionths of a second since 1970.
type Micros = i64;

fn moment(micros: Micros) -> Result<Timestamp, sqlx::Error> {
    Timestamp::from_microsecond(micros).map_err(unexpected)
}

fn moments(micros: Option<Micros>) -> Result<Option<Timestamp>, sqlx::Error> {
    micros.map(moment).transpose()
}

fn unexpected(problem: impl std::error::Error + Send + Sync + 'static) -> sqlx::Error {
    sqlx::Error::Decode(Box::new(problem))
}
