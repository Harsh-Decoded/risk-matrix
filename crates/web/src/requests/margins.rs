//! Margins beyond those that travel with the live figures: the steps of one, deliveries, one lot of a contract, and what
//! was kept of a day.

use std::collections::{HashMap, HashSet};

use axum::Json;
use axum::extract::State;
use jiff::Timestamp;
use jiff::civil::Date;
use margin::{KeptMargin, PeakOf, Sample, SampleKind, SampleState};
use rpc::margins::{Delivery, LotMargin, LotSide};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::contracts::{ContractFields, DAYS_AT_MOST, one_or_all, search_for};
use super::holders::{self, Holder};
use super::{Answer, Asked, Named, Web, newest_day, segment};
use crate::guard::Asker;
use crate::problem::Problem;

#[derive(Serialize)]
pub struct MarginSteps {
    /// Lines for a person to read.
    pub text: String,
}

pub async fn steps(State(web): Web, asker: Asker, Named(code): Named<String>) -> Answer<MarginSteps> {
    let code = code.trim().to_uppercase();
    if !asker.person.may_see(&code) {
        return Err(Problem::not_there("This client"));
    }
    Ok(Json(MarginSteps { text: rpc::margins::explain(web.core.clone(), code).await? }))
}

#[derive(Serialize)]
pub struct Deliveries {
    pub deliveries: Vec<DeliveryLine>,
}

/// Numbers are decimals as text.
#[derive(Serialize)]
pub struct DeliveryLine {
    pub client: String,
    pub name: Option<String>,
    pub segment: String,
    pub underlying: String,
    pub expiry: String,
    pub trading_days_left: u32,
    /// Those that the client gets, below zero when the client has to deliver them. Empty while the share has no price.
    pub shares: Option<String>,
    /// Those that need a margin.
    pub charged: Option<String>,
    pub price: Option<String>,
    pub rate: Option<String>,
    pub step: String,
    /// Empty without the price or the rate.
    pub margin: Option<String>,
}

impl DeliveryLine {
    pub fn new(of: Delivery, name: Option<String>) -> Self {
        Self {
            name,
            client: of.client,
            segment: of.segment,
            underlying: of.underlying,
            expiry: of.expiry,
            trading_days_left: of.trading_days_left,
            shares: of.shares,
            charged: of.charged,
            price: of.price,
            rate: of.rate,
            step: of.step,
            margin: of.margin,
        }
    }
}

pub async fn deliveries(State(web): Web, asker: Asker) -> Answer<Deliveries> {
    let mut all = rpc::margins::deliveries(web.core.clone()).await?;
    all.retain(|d| asker.person.may_see(&d.client));
    let codes: HashSet<String> = all.iter().map(|d| d.client.clone()).collect();
    let codes: Vec<String> = codes.into_iter().collect();
    let names = reference::client_names(&mut *web.database.acquire().await?, &codes).await?;
    let names: HashMap<String, String> = names.into_iter().collect();
    let line = |delivery: Delivery| {
        let name = names.get(&delivery.client).cloned();
        DeliveryLine::new(delivery, name)
    };
    Ok(Json(Deliveries { deliveries: all.into_iter().map(line).collect() }))
}

#[derive(Deserialize)]
pub struct LotSearch {
    #[serde(default)]
    segment: String,
    #[serde(default)]
    words: String,
}

#[derive(Serialize)]
pub struct LotMargins {
    /// The present day, the only one that has margins. Empty when none is loaded.
    pub day: Option<Date>,
    /// All that were found. The list has only the first of them.
    pub found: i64,
    pub contracts: Vec<LotLine>,
}

#[derive(Serialize)]
pub struct LotLine {
    #[serde(flatten)]
    pub contract: ContractFields,
    /// What one lot stands for, in rupees as text.
    pub value: Option<String>,
    pub bought: LotParts,
    pub sold: LotParts,
}

/// The margin of one lot, in rupees as text.
#[derive(Serialize)]
pub struct LotParts {
    /// Why there is no margin. Then the rest is empty.
    pub missing: Option<String>,
    pub total: Option<String>,
    pub span: Option<String>,
    pub exposure: Option<String>,
    pub additional: Option<String>,
    pub cash: Option<String>,
}

impl From<LotSide> for LotParts {
    fn from(of: LotSide) -> Self {
        let is_known = of.missing.is_empty();
        let known = |text: String| is_known.then_some(text);
        Self {
            missing: (!is_known).then_some(of.missing),
            total: known(of.total),
            span: known(of.span),
            exposure: known(of.exposure),
            additional: known(of.additional),
            cash: known(of.cash),
        }
    }
}

impl LotLine {
    pub fn new(contract: ContractFields, margin: Option<LotMargin>) -> Self {
        let LotMargin { value, bought, sold, .. } = margin.unwrap_or_default();
        let unknown =
            || LotSide { missing: "the calculation does not have this contract".into(), ..LotSide::default() };
        let side = |of: Option<LotSide>| of.unwrap_or_else(unknown).into();
        Self { contract, value, bought: side(bought), sold: side(sold) }
    }
}

pub async fn per_lot(State(web): Web, Asked(search): Asked<LotSearch>) -> Answer<LotMargins> {
    let segments = one_or_all(&search.segment)?;
    let mut db = web.database.acquire().await?;
    let Some(day) = newest_day(&mut db).await? else {
        return Ok(Json(LotMargins { day: None, found: 0, contracts: Vec::new() }));
    };
    let found = search_for(&mut db, day, &segments, &search.words).await?;
    drop(db);
    let ids = found.contracts.iter().map(|c| c.id).collect();
    let margins = rpc::margins::lot_margins(web.core.clone(), ids).await?;
    let mut margins: HashMap<i64, LotMargin> = margins.into_iter().map(|m| (m.contract, m)).collect();
    let line = |contract: ContractFields| {
        let margin = margins.remove(&contract.id);
        LotLine::new(contract, margin)
    };
    Ok(Json(LotMargins {
        day: Some(day),
        found: found.found,
        contracts: found.contracts.into_iter().map(line).collect(),
    }))
}

#[derive(Deserialize)]
pub struct WhichMargins {
    day: Option<Date>,
    /// Empty: all segments together.
    #[serde(default)]
    segment: String,
}

#[derive(Serialize)]
pub struct KeptMargins {
    /// Every day that can be asked for, the newest first.
    pub days: Vec<Date>,
    /// The one that was asked for, or else the present one. Empty when no day is loaded.
    pub day: Option<Date>,
    /// Those that have come so far.
    pub moments: Vec<Moment>,
    pub clients: Vec<KeptLine>,
}

/// One at which the margins of the day were kept, as the clearing corporations look at them.
#[derive(Serialize)]
pub struct Moment {
    pub at: Timestamp,
    /// The end of trading, and not a moment at random.
    pub is_close: bool,
    /// The margins were not calculated then.
    pub is_missed: bool,
}

/// Amounts are decimals as text, in rupees.
#[derive(Serialize)]
pub struct KeptLine {
    #[serde(flatten)]
    pub holder: Holder,
    pub peak: Option<KeptPeak>,
    /// What the client had with the broker. Empty when nobody has entered any funds.
    pub funds: Option<String>,
    /// How much of the peak the funds did not cover. Only of all segments together, because the funds stand for all.
    pub shortfall: Option<String>,
    /// One for each of the moments. Empty where the client had no margin.
    pub samples: Vec<Option<KeptSample>>,
}

#[derive(Serialize)]
pub struct KeptPeak {
    /// Empty when nothing of it could be calculated.
    pub margin: Option<String>,
    pub at: Timestamp,
    /// Otherwise something was missing, and the margin was higher.
    pub is_complete: bool,
    /// The margin file that it was calculated with.
    pub file: Option<String>,
}

#[derive(Serialize)]
pub struct KeptSample {
    /// Empty when nothing of it could be calculated.
    pub margin: Option<String>,
    pub is_complete: bool,
}

fn text(number: Decimal) -> String {
    number.normalize().to_string()
}

/// An incomplete zero stands for a margin of which nothing is known.
fn known(margin: Decimal, is_complete: bool) -> Option<String> {
    (is_complete || !margin.is_zero()).then(|| text(margin))
}

fn shortfall(peak: Decimal, funds: Decimal) -> Option<Decimal> {
    Some(peak - funds.max(Decimal::ZERO)).filter(|short| *short > Decimal::ZERO)
}

impl KeptLine {
    pub fn new(holder: Holder, kept: KeptMargin, moments: &[Sample], funds: Option<Decimal>, of: PeakOf) -> Self {
        let short = kept.peak.as_ref().zip(funds).and_then(|(peak, funds)| shortfall(peak.margin, funds));
        let sample = |moment: &Sample| {
            let of = kept.samples.iter().find(|s| s.number == moment.number)?;
            Some(KeptSample { margin: known(of.margin, of.is_complete), is_complete: of.is_complete })
        };
        Self {
            holder,
            funds: funds.map(text),
            shortfall: short.filter(|_| of == PeakOf::Everything).map(text),
            samples: moments.iter().map(sample).collect(),
            peak: kept.peak.map(|peak| KeptPeak {
                margin: known(peak.margin, peak.is_complete),
                at: peak.at,
                is_complete: peak.is_complete,
                file: peak.file.map(|name| name.to_string()),
            }),
        }
    }
}

pub async fn kept(State(web): Web, asker: Asker, Asked(asked): Asked<WhichMargins>) -> Answer<KeptMargins> {
    let of = match asked.segment.as_str() {
        "" => PeakOf::Everything,
        code => PeakOf::Segment(segment(code)?),
    };
    let mut db = web.database.acquire().await?;
    let days = reference::loaded_days(&mut db, DAYS_AT_MOST).await?;
    let day = if asked.day.is_some() { asked.day } else { newest_day(&mut db).await? };
    let Some(day) = day else {
        return Ok(Json(KeptMargins { days, day, moments: Vec::new(), clients: Vec::new() }));
    };
    let margin::KeptMargins { mut moments, mut clients } = margin::read_kept_margins(&mut db, day, of).await?;
    clients.retain(|code, _| asker.person.may_see(code));
    let now = Timestamp::now();
    let is_missed = |sample: &Sample| sample.state(now) == SampleState::Missed;
    moments.retain(|sample| sample.taken_at.is_some() || is_missed(sample));
    let funds = reference::read_funds(&mut db, day).await?.by_client;
    let names = holders::Names::of(&mut db, clients.keys().map(String::as_str)).await?;
    let line = |(code, kept): (String, KeptMargin)| {
        let funds = funds.get(&code).map(reference::ClientFunds::total);
        KeptLine::new(names.holder(code), kept, &moments, funds, of)
    };
    let clients = clients.into_iter().map(line).collect();
    let moment = |s: &Sample| Moment { at: s.at, is_close: s.kind == SampleKind::Close, is_missed: is_missed(s) };
    Ok(Json(KeptMargins { days, day: Some(day), moments: moments.iter().map(moment).collect(), clients }))
}
