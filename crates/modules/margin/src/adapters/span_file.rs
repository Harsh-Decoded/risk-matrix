//! SPAN files, which NSE Clearing, ICCL and MCXCCL publish in the same XML format.
//!
//! The first part lists portfolios: the underlyings with their prices, then futures and options with a price, a delta and
//! 16 losses each. The second part defines the commodities: which portfolios belong together, and which spreads offset.

use std::collections::HashMap;
use std::str::FromStr;

use jiff::civil::Date;
use reference::files::{FileProblem, Refused};
use reference::{Identity, Side};
use rust_decimal::Decimal;

use super::xml::{Node, walk};
use crate::domain::risk_file::{
    Commodity, CommodityLeg, CommoditySpread, ContractRisk, LegSide, MonthSpread, RiskFile, SCENARIOS, SpreadLeg,
};

const HOME_CURRENCY: &str = "INR";

/// What a SPAN file gave, and what in it could not be used.
#[derive(Debug, Default)]
pub struct SpanFile {
    pub file: RiskFile,
    pub bad: Refused,
}

/// Portfolios are futures, options, or what they depend on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Underlying,
    Futures,
    Options,
}

impl Kind {
    /// By the name of the element that lists the portfolio.
    fn of_portfolio(name: &str) -> Option<Self> {
        match name {
            "phyPf" | "equityPf" => Some(Self::Underlying),
            "futPf" => Some(Self::Futures),
            // options on an index, a future, a share
            "oopPf" | "oofPf" | "ooePf" | "oosPf" => Some(Self::Options),
            _ => None,
        }
    }

    /// By the word with which a commodity names the kind.
    fn of_link(name: &str) -> Option<Self> {
        match name {
            "PHY" | "EQTY" | "EQUITY" => Some(Self::Underlying),
            "FUT" => Some(Self::Futures),
            "OOP" | "OOF" | "OOE" | "OOS" => Some(Self::Options),
            _ => None,
        }
    }
}

pub fn read(bytes: &[u8]) -> Result<SpanFile, FileProblem> {
    let mut parts = Parts::default();
    let is_wanted = |name: &str| {
        Kind::of_portfolio(name).is_some() || matches!(name, "ccDef" | "interSpreads" | "curConv" | "date")
    };
    walk(bytes, is_wanted, |node, line| parts.add(&node, line))?;
    parts.finish()
}

/// How a portfolio names one of its contracts.
type Place = (String, String);

/// A contract whose commodity and underlying are not looked up yet: the file may name them later.
struct Draft {
    identity: Identity,
    kind: Kind,
    portfolio: String,
    currency: String,
    underlying: Option<Place>,
    risk: ContractRisk,
    line: u64,
}

#[derive(Default)]
struct Parts {
    date: Option<Date>,
    /// Prices of underlyings and futures; the futures also have an expiry.
    prices: HashMap<Place, (Decimal, Option<Date>)>,
    contracts: Vec<Draft>,
    commodities: Vec<Commodity>,
    portfolios: HashMap<(Kind, String), usize>,
    commodity_spreads: Vec<Node>,
    /// Rupees for one unit of a currency.
    currencies: HashMap<String, Decimal>,
    bad: Refused,
}

impl Parts {
    fn add(&mut self, node: &Node, line: u64) {
        match (node.name.as_str(), Kind::of_portfolio(&node.name)) {
            (_, Some(Kind::Underlying)) => self.underlyings(node),
            (_, Some(Kind::Futures)) => self.futures(node, line),
            (_, Some(Kind::Options)) => self.options(node, line),
            ("ccDef", _) => match self.commodity(node) {
                Ok(()) => {}
                Err(reason) => self.bad.add(reason, line),
            },
            ("interSpreads", _) => self.commodity_spreads.extend(node.all("dSpread").map(copy)),
            ("curConv", _) if node.text_of("toCur").is_none_or(|to| to == HOME_CURRENCY) => {
                if let (Some(from), Ok(rate)) = (node.text_of("fromCur"), number(node, "factor", "a currency rate")) {
                    self.currencies.insert(from.to_string(), rate);
                }
            }
            ("date", _) => self.date = self.date.or_else(|| day(&node.text)),
            _ => {}
        }
    }

    fn underlyings(&mut self, node: &Node) {
        let portfolio = node.text_of("pfId").unwrap_or_default();
        for item in node.all("phy").chain(node.all("equity")) {
            if let (Some(id), Ok(price)) = (item.text_of("cId"), number(item, "p", "a price")) {
                self.prices.insert((portfolio.to_string(), id.to_string()), (price, None));
            }
        }
    }

    fn futures(&mut self, node: &Node, line: u64) {
        let (code, currency, id) = header(node);
        for item in node.all("fut") {
            let read = || -> Result<(Date, ContractRisk), String> {
                let expiry = expiry(item)?;
                let price = number(item, "p", "a price")?;
                let factor =
                    item.first("cvf").or(node.first("cvf")).map_or(Ok(Decimal::ONE), |n| above_zero(&n.text))?;
                Ok((expiry, risk(item, item, None, expiry, price, factor)?))
            };
            match read() {
                Ok((expiry, risk)) => {
                    if let Some(place) = item.text_of("cId") {
                        self.prices.insert((id.clone(), place.to_string()), (risk.value, Some(expiry)));
                    }
                    self.contracts.push(Draft {
                        identity: Identity::Future { symbol: code.clone(), expiry },
                        kind: Kind::Futures,
                        portfolio: code.clone(),
                        currency: currency.clone(),
                        underlying: place_of_underlying(item),
                        risk,
                        line,
                    });
                }
                Err(reason) => self.bad.add(reason, line),
            }
        }
    }

    fn options(&mut self, node: &Node, line: u64) {
        let (code, currency, _) = header(node);
        for series in node.all("series") {
            for item in series.all("opt") {
                let read = || -> Result<(Identity, ContractRisk), String> {
                    let expiry = expiry(series)?;
                    let side = match item.text_of("o") {
                        Some("C") => Side::Call,
                        Some("P") => Side::Put,
                        _ => return Err("an option is neither call nor put".into()),
                    };
                    let strike = number(item, "k", "a strike")?.normalize();
                    let price = number(item, "p", "a price")?;
                    let factor = [item, series, node].into_iter().find_map(|n| n.first("cvf"));
                    let factor = factor.map_or(Ok(Decimal::ONE), |n| above_zero(&n.text))?;
                    let identity = Identity::Option { symbol: code.clone(), expiry, strike, side };
                    Ok((identity, risk(item, series, Some(side), expiry, price, factor)?))
                };
                match read() {
                    Ok((identity, risk)) => self.contracts.push(Draft {
                        identity,
                        kind: Kind::Options,
                        portfolio: code.clone(),
                        currency: currency.clone(),
                        underlying: place_of_underlying(item).or_else(|| place_of_underlying(series)),
                        risk,
                        line,
                    }),
                    Err(reason) => self.bad.add(reason, line),
                }
            }
        }
    }

    fn commodity(&mut self, node: &Node) -> Result<(), String> {
        let code = node.text_of("cc").ok_or("a commodity has no code")?;
        let mut tiers = HashMap::new();
        for tier in node.all("intraTiers").flat_map(|t| t.all("tier")) {
            let (Some(name), Some(from), Some(to)) = (tier.text_of("tn"), tier.text_of("sPe"), tier.text_of("ePe"))
            else {
                continue;
            };
            let (Some((from, _)), Some((_, to))) = (period(from), period(to)) else {
                return Err("a group of expiries has no dates".into());
            };
            tiers.insert(name, (from, to));
        }
        let rate = currency_rate(&self.currencies, node.text_of("currency"))?;
        let spreads = node.all("dSpread").map(|s| month_spread(s, &tiers, rate)).collect::<Result<Vec<_>, _>>()?;
        let minimum = node.first("somTiers").and_then(|t| t.first("tier")).and_then(|t| t.first("rate"));
        let short_option_minimum =
            minimum.map_or(Ok(Decimal::ZERO), |r| number(r, "val", "a short option minimum"))? * rate;
        let at = self.commodities.len();
        for link in node.all("pfLink") {
            if let (Some(portfolio), Some(kind)) =
                (link.text_of("pfCode"), link.text_of("pfType").and_then(Kind::of_link))
            {
                self.portfolios.insert((kind, portfolio.to_string()), at);
            }
        }
        self.commodities.push(Commodity { code: code.to_string(), spreads, short_option_minimum });
        Ok(())
    }

    fn finish(mut self) -> Result<SpanFile, FileProblem> {
        if self.contracts.is_empty() || self.commodities.is_empty() {
            return Err(FileProblem::Unreadable("it has no contracts or no commodities".into()));
        }
        let mut contracts = HashMap::with_capacity(self.contracts.len());
        for draft in std::mem::take(&mut self.contracts) {
            let line = draft.line;
            match self.settle(draft) {
                Ok((identity, risk)) => {
                    if contracts.insert(identity, risk).is_some() {
                        self.bad.add("the contract stands in the file twice".into(), line);
                    }
                }
                Err(reason) => self.bad.add(reason, line),
            }
        }
        let places: HashMap<&str, usize> =
            self.commodities.iter().enumerate().map(|(at, c)| (c.code.as_str(), at)).collect();
        let mut commodity_spreads = Vec::new();
        for node in &self.commodity_spreads {
            match commodity_spread(node, &places) {
                Ok(spread) => commodity_spreads.extend(spread),
                Err(reason) => self.bad.add(reason, 0),
            }
        }
        let file = RiskFile { date: self.date, commodities: self.commodities, commodity_spreads, contracts };
        Ok(SpanFile { file, bad: self.bad })
    }

    /// Looks up what a contract depends on and which commodity it belongs to, and turns its amounts into rupees.
    fn settle(&self, draft: Draft) -> Result<(Identity, ContractRisk), String> {
        let Draft { identity, kind, portfolio, currency, underlying, mut risk, .. } = draft;
        risk.commodity =
            *self.portfolios.get(&(kind, portfolio)).ok_or("the contract belongs to no commodity of the file")?;
        if let Some((price, expiry)) = underlying.and_then(|place| self.prices.get(&place)) {
            risk.underlying_value = Some(*price);
            risk.month = expiry.unwrap_or(risk.month);
        }
        let rate = currency_rate(&self.currencies, Some(&currency))?;
        if rate != Decimal::ONE {
            risk.value *= rate;
            risk.underlying_value = risk.underlying_value.map(|v| v * rate);
            risk.losses.iter_mut().for_each(|loss| *loss *= rate);
        }
        Ok((identity, risk))
    }
}

/// Code, currency and number of a portfolio.
fn header(node: &Node) -> (String, String, String) {
    let text = |name| node.text_of(name).unwrap_or_default().to_string();
    (text("pfCode"), node.text_of("currency").unwrap_or(HOME_CURRENCY).to_string(), text("pfId"))
}

fn place_of_underlying(node: &Node) -> Option<Place> {
    let place = node.first("undC")?;
    Some((place.text_of("pfId")?.to_string(), place.text_of("cId")?.to_string()))
}

/// `scaled` is the element with the scaling factor: the future itself, or the series of an option.
fn risk(
    item: &Node,
    scaled: &Node,
    option: Option<Side>,
    month: Date,
    value: Decimal,
    factor: Decimal,
) -> Result<ContractRisk, String> {
    let array = item.first("ra").ok_or("a contract has no scenario losses")?;
    let mut losses = [Decimal::ZERO; SCENARIOS];
    let mut count = 0;
    for (at, loss) in array.all("a").enumerate() {
        *losses.get_mut(at).ok_or("a contract has more than 16 scenario losses")? =
            decimal(&loss.text).ok_or("a scenario loss is not a number")?;
        count = at + 1;
    }
    if count != SCENARIOS {
        return Err("a contract has fewer than 16 scenario losses".into());
    }
    let scale = scaled.first("sc").map_or(Ok(Decimal::ONE), |n| above_zero(&n.text))?;
    // the delta beside the losses is the one over all scenarios; the contract's own delta is for today's price only
    let delta = number(array, "d", "a delta")? * scale;
    Ok(ContractRisk { commodity: 0, option, month, value, underlying_value: None, losses, delta, factor })
}

fn month_spread(node: &Node, tiers: &HashMap<&str, (Date, Date)>, rate: Decimal) -> Result<MonthSpread, String> {
    let legs: Vec<&Node> = node.children.iter().filter(|c| matches!(c.name.as_str(), "pLeg" | "tLeg")).collect();
    let [first, second] = legs[..] else { return Err("a spread between expiries has not two legs".into()) };
    let leg = |node: &Node| -> Result<SpreadLeg, String> {
        let (from, to) = match (node.text_of("pe"), node.text_of("tn")) {
            (Some(expiry), _) => period(expiry),
            (None, Some(tier)) => tiers.get(tier).copied(),
            (None, None) => None,
        }
        .ok_or("a spread between expiries names an expiry that is not known")?;
        Ok(SpreadLeg { from, to, side: side(node)?, ratio: ratio(node)? })
    };
    let charge = node.first("rate").ok_or("a spread between expiries has no charge")?;
    Ok(MonthSpread { legs: [leg(first)?, leg(second)?], charge: number(charge, "val", "a spread charge")? * rate })
}

/// `None` for an empty entry, which files without such spreads have.
fn commodity_spread(node: &Node, places: &HashMap<&str, usize>) -> Result<Option<CommoditySpread>, String> {
    let legs: Vec<&Node> = node.children.iter().filter(|c| matches!(c.name.as_str(), "pLeg" | "tLeg")).collect();
    if legs.is_empty() {
        return Ok(None);
    }
    let legs = legs.into_iter().map(|leg| {
        let commodity = leg.text_of("cc").and_then(|code| places.get(code));
        let commodity = *commodity.ok_or("a spread names a commodity that is not in the file")?;
        Ok(CommodityLeg { commodity, side: side(leg)?, ratio: ratio(leg)? })
    });
    let legs = legs.collect::<Result<Vec<_>, String>>()?;
    let rate = node.first("rate").ok_or("a spread between commodities has no credit")?;
    Ok(Some(CommoditySpread { legs, credit: number(rate, "val", "a spread credit")? }))
}

fn side(leg: &Node) -> Result<LegSide, String> {
    match leg.text_of("rs") {
        Some("A") => Ok(LegSide::A),
        Some("B") => Ok(LegSide::B),
        _ => Err("a leg of a spread has no side".into()),
    }
}

fn ratio(leg: &Node) -> Result<Decimal, String> {
    leg.text_of("i").map_or(Ok(Decimal::ONE), above_zero)
}

fn currency_rate(rates: &HashMap<String, Decimal>, currency: Option<&str>) -> Result<Decimal, String> {
    match currency {
        None | Some(HOME_CURRENCY) => Ok(Decimal::ONE),
        Some(other) => rates.get(other).copied().ok_or_else(|| format!("the file has no rate for {other}")),
    }
}

fn copy(node: &Node) -> Node {
    Node { name: node.name.clone(), text: node.text.clone(), children: node.children.iter().map(copy).collect() }
}

fn decimal(text: &str) -> Option<Decimal> {
    Decimal::from_str(text).or_else(|_| Decimal::from_scientific(text)).ok()
}

/// `what` names the value in words, such as "a price".
fn number(node: &Node, name: &str, what: &str) -> Result<Decimal, String> {
    let text = node.text_of(name).ok_or_else(|| format!("{what} is missing"))?;
    decimal(text).ok_or_else(|| format!("{what} is not a number"))
}

fn above_zero(text: &str) -> Result<Decimal, String> {
    decimal(text).filter(|d| *d > Decimal::ZERO).ok_or_else(|| "a factor is not a number above zero".to_string())
}

fn expiry(node: &Node) -> Result<Date, String> {
    let text = node.text_of("pe").ok_or("an expiry is missing")?;
    day(text).ok_or_else(|| "an expiry is not a date".to_string())
}

/// `20261229`
fn day(text: &str) -> Option<Date> {
    let digits = text.trim();
    (digits.len() == 8 && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| Date::strptime("%Y%m%d", digits).ok())
        .flatten()
}

/// The first and the last day that `20261229` or `202612` stands for. A month can also be written with the day 00.
fn period(text: &str) -> Option<(Date, Date)> {
    if let Some(day) = day(text) {
        return Some((day, day));
    }
    let month = match text.len() {
        6 => text,
        8 if text.ends_with("00") => &text[..6],
        _ => return None,
    };
    let first = day(&format!("{month}01"))?;
    Some((first, first.last_of_month()))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use rust_decimal::dec;

    use super::*;

    const JAN: Date = date(2027, 1, 28);

    fn losses(first: i64) -> String {
        (0..16).map(|n| format!("<a>{}.25</a>", first + n)).collect()
    }

    /// A small file with one index and one share, as NSE Clearing lays it out.
    pub(crate) fn sample() -> String {
        let (future, call) = (losses(100), losses(-50));
        format!(
            "<?xml version=\"1.0\"?>\n<spanFile><fileFormat>4.00</fileFormat><pointInTime><date>20270104</date>\
<clearingOrg><exchange>\n\
<phyPf><pfId>1</pfId><pfCode>ALPHA</pfCode><currency>INR</currency><phy><cId>1</cId><p>1000.50</p></phy></phyPf>\n\
<futPf><pfId>2</pfId><pfCode>ALPHA</pfCode><currency>INR</currency>\
<fut><cId>7</cId><pe>20270128</pe><p>1005.00</p><d>1</d><cvf>1.00</cvf><sc>1.0</sc>\
<undC><pfId>1</pfId><cId>1</cId></undC><ra><r>1</r>{future}<d>1.0000</d></ra></fut></futPf>\n\
<oopPf><pfId>3</pfId><pfCode>ALPHA</pfCode><currency>INR</currency><cvf>9.00</cvf>\
<series><pe>20270128</pe><cvf>1.00</cvf><sc>1.0</sc><undC><pfId>1</pfId><cId>1</cId></undC>\
<opt><cId>1</cId><o>C</o><k>1000.00</k><p>42.10</p><d>0.55</d><ra><r>1</r>{call}<d>0.5432</d></ra></opt>\
<opt><cId>2</cId><o>P</o><k>1000.00</k><p>oops</p><d>0.55</d><ra><r>1</r>{call}<d>-0.4</d></ra></opt>\
</series></oopPf></exchange>\n\
<ccDef><cc>ALPHA</cc><currency>INR</currency>\
<pfLink><pfCode>ALPHA</pfCode><pfType>FUT</pfType></pfLink><pfLink><pfCode>ALPHA</pfCode><pfType>OOP</pfType></pfLink>\
<dSpread><spread>1</spread><rate><r>1</r><val>17.50</val></rate>\
<pLeg><cc>ALPHA</cc><pe>20270128</pe><rs>A</rs><i>1.0</i></pLeg>\
<pLeg><cc>ALPHA</cc><pe>20270225</pe><rs>B</rs><i>1.0</i></pLeg></dSpread>\
<somTiers><tier><tn>0</tn><rate><r>1</r><val>0</val></rate></tier></somTiers></ccDef>\n\
<interSpreads><dSpread><spread></spread><rate><r></r><val></val></rate></dSpread></interSpreads>\
</clearingOrg></pointInTime></spanFile>"
        )
    }

    fn option(side: Side) -> Identity {
        Identity::Option { symbol: "ALPHA".into(), expiry: JAN, strike: dec!(1000), side }
    }

    #[test]
    fn a_future_and_an_option_are_read_with_their_losses_and_underlying() {
        let read = read(sample().as_bytes()).unwrap();
        assert_eq!(read.file.date, Some(date(2027, 1, 4)));
        let future = &read.file.contracts[&Identity::Future { symbol: "ALPHA".into(), expiry: JAN }];
        assert_eq!((future.value, future.underlying_value, future.delta), (dec!(1005), Some(dec!(1000.5)), dec!(1)));
        assert_eq!((future.losses[0], future.losses[15]), (dec!(100.25), dec!(115.25)));
        let call = &read.file.contracts[&option(Side::Call)];
        assert_eq!((call.option, call.month, call.value), (Some(Side::Call), JAN, dec!(42.1)));
        assert_eq!(call.delta, dec!(0.5432), "the delta over all scenarios, not the one for today's price");
        assert_eq!(call.factor, dec!(1), "the factor of the series, not that of the portfolio");
    }

    #[test]
    fn spreads_between_expiries_are_read_in_order() {
        let read = read(sample().as_bytes()).unwrap();
        let [commodity] = &read.file.commodities[..] else { panic!("one commodity") };
        let spread = &commodity.spreads[0];
        assert_eq!((commodity.code.as_str(), spread.charge), ("ALPHA", dec!(17.5)));
        let feb = date(2027, 2, 25);
        assert_eq!((spread.legs[0].from, spread.legs[0].side), (JAN, LegSide::A));
        assert_eq!((spread.legs[1].from, spread.legs[1].to, spread.legs[1].side), (feb, feb, LegSide::B));
        assert!(read.file.commodity_spreads.is_empty(), "the entry is there but has no legs");
    }

    #[test]
    fn e2_a_contract_that_cannot_be_read_is_counted_with_its_reason() {
        let read = read(sample().as_bytes()).unwrap();
        assert!(!read.file.contracts.contains_key(&option(Side::Put)));
        let reasons: Vec<_> = read.bad.reasons().map(|(r, c)| (r.to_string(), c.lines, c.first_line)).collect();
        assert_eq!(reasons, [("a price is not a number".to_string(), 1, 5)]);
        let short = sample().replacen("<a>100.25</a>", "", 1);
        let read = super::read(short.as_bytes()).unwrap();
        assert!(read.bad.reasons().any(|(r, _)| r == "a contract has fewer than 16 scenario losses"));
    }

    #[test]
    fn e2_a_file_without_contracts_is_refused() {
        assert!(matches!(read(b"<spanFile><date>20270104</date></spanFile>"), Err(FileProblem::Unreadable(_))));
    }

    /// MCX groups expiries by month, has options on futures, and spreads between commodities.
    #[test]
    fn a_file_with_groups_of_expiries_and_spreads_between_commodities_is_read() {
        let (big, small) = (losses(100), losses(10));
        let future = |id: i64, code: &str, losses: &str| {
            format!(
                "<futPf><pfId>{id}</pfId><pfCode>{code}</pfCode><fut><cId>4</cId><pe>20270119</pe><p>6000</p>\
<cvf>100</cvf><ra>{losses}<d>1</d></ra></fut></futPf>"
            )
        };
        let commodity = |code: &str| {
            format!(
                "<ccDef><cc>{code}</cc><pfLink><pfCode>{code}</pfCode><pfType>FUT</pfType></pfLink>\
<pfLink><pfCode>{code}</pfCode><pfType>OOF</pfType></pfLink>\
<intraTiers><tier><tn>1</tn><sPe>202701</sPe><ePe>202702</ePe></tier></intraTiers>\
<dSpread><rate><val>50</val></rate><tLeg><tn>1</tn><rs>A</rs><i>1</i></tLeg><tLeg><tn>1</tn><rs>B</rs><i>1</i></tLeg>\
</dSpread><somTiers><tier><rate><val>25</val></rate></tier></somTiers></ccDef>"
            )
        };
        let text = format!(
            "<spanFile>{}{}<oofPf><pfId>3</pfId><pfCode>BIG</pfCode><series><pe>20270114</pe><undC><pfId>1</pfId>\
<cId>4</cId></undC><opt><o>P</o><k>6100</k><p>150</p><ra>{big}<d>-0.5</d></ra></opt></series></oofPf>{}{}\
<interSpreads><dSpread><rate><val>0.75</val></rate><tLeg><cc>BIG</cc><rs>A</rs><i>1</i></tLeg>\
<tLeg><cc>SMALL</cc><rs>B</rs><i>10</i></tLeg></dSpread></interSpreads></spanFile>",
            future(1, "BIG", &big),
            future(2, "SMALL", &small),
            commodity("BIG"),
            commodity("SMALL"),
        );
        let read = read(text.as_bytes()).unwrap();
        assert_eq!(read.bad.total(), 0, "{:?}", read.bad);
        let expiry = date(2027, 1, 14);
        let put = Identity::Option { symbol: "BIG".into(), expiry, strike: dec!(6100), side: Side::Put };
        let put = &read.file.contracts[&put];
        assert_eq!((put.month, put.underlying_value), (date(2027, 1, 19), Some(dec!(6000))), "it counts as its future");
        let big = &read.file.commodities[0];
        let leg = &big.spreads[0].legs[0];
        assert_eq!((leg.from, leg.to), (date(2027, 1, 1), date(2027, 2, 28)));
        assert_eq!(big.short_option_minimum, dec!(25));
        let spread = &read.file.commodity_spreads[0];
        assert_eq!((spread.credit, spread.legs[1].commodity, spread.legs[1].ratio), (dec!(0.75), 1, dec!(10)));
    }

    #[test]
    fn amounts_in_another_currency_become_rupees() {
        let text = sample().replace("<currency>INR</currency>", "<currency>USD</currency>");
        let without_rate = read(text.as_bytes());
        assert!(without_rate.is_err(), "no contract can be used, so the file cannot");
        let rate = "<curConv><fromCur>USD</fromCur><toCur>INR</toCur><factor>90</factor></curConv><exchange>";
        let read = read(text.replace("<exchange>", rate).as_bytes()).unwrap();
        let call = &read.file.contracts[&option(Side::Call)];
        assert_eq!((call.value, call.losses[0], call.delta), (dec!(3789), dec!(-4522.5), dec!(0.5432)));
        assert_eq!(read.file.commodities[0].spreads[0].charge, dec!(1575));
    }
}
