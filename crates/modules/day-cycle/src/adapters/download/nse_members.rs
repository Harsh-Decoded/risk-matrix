//! NSE's site for its members: sign in, fetch, sign out. Only one session at a time is allowed for a login.

use std::path::Path;
use std::time::Duration;

use aes::Aes256;
use aes::cipher::{Array, BlockCipherEncrypt, KeyInit};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hyper::StatusCode;
use serde_json::{Value, json};

use super::http::{self, Request};
use super::{Fault, LARGEST, Secured};
use crate::domain::logins::NseLogin;

const SITE: &str = "https://www.connect2nse.com/extranet-api";
const LONGEST_ANSWER: u64 = 1 << 20;
/// It can take minutes before the site begins to send a file.
const ANSWER_WITHIN: Duration = Duration::from_secs(300);

/// Wrong login, login closed, member not entitled, too many tries.
const WRONG_LOGIN: [i64; 5] = [701, 702, 703, 704, 956];
const OUT_OF_ORDER: [i64; 2] = [605, 925];
const NOT_FOUND: [i64; 5] = [709, 712, 713, 714, 715];

pub struct Session<'a> {
    secured: &'a Secured,
    login: &'a NseLogin,
    token: String,
}

impl<'a> Session<'a> {
    pub async fn sign_in(secured: &'a Secured, login: &'a NseLogin) -> Result<Self, Fault> {
        let password =
            encrypted(&login.password, &login.key).map_err(|why| Fault::Refused { why: why.into(), is_wrong: true })?;
        let body = json!({ "memberCode": login.member, "loginId": login.login, "password": password });
        let url = format!("{SITE}/login/2.0");
        let request = Request { url: &url, token: None, json: Some(body.to_string()), answer_within: ANSWER_WITHIN };
        let answer = http::ask(secured, request).await?;
        let status = answer.status();
        let said = said(http::read(answer, LONGEST_ANSWER).await?);
        match said.get("token").and_then(Value::as_str) {
            Some(token) if status == StatusCode::OK && !token.is_empty() => {
                Ok(Self { secured, login, token: token.to_string() })
            }
            _ => Err(refusal(status, &said)),
        }
    }

    pub async fn fetch(&self, segment: &str, folder: &str, file: &str, to: &Path) -> Result<(), Fault> {
        let [segment, folder, file] = [segment, folder, file].map(in_address);
        let url = format!("{SITE}/common/file/download/2.0?segment={segment}&folderPath={folder}&filename={file}");
        let request = Request { url: &url, token: Some(&self.token), json: None, answer_within: ANSWER_WITHIN };
        let answer = http::ask(self.secured, request).await?;
        let status = answer.status();
        let kind = answer.headers().get(hyper::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default();
        if status == StatusCode::OK && !kind.contains("json") && !http::is_page(&answer) {
            return http::save(answer, to, LARGEST).await;
        }
        let said = said(http::read(answer, LONGEST_ANSWER).await?);
        if status == StatusCode::NOT_FOUND || codes(&said).iter().any(|c| NOT_FOUND.contains(c)) {
            return Err(Fault::NotThere("the site says that there is no such file".into()));
        }
        Err(Fault::Broken(describe(status, &said)))
    }

    /// Otherwise the site counts the session for an hour, and nobody else can sign in with this login.
    pub async fn sign_out(self) {
        let body = json!({ "memberCode": self.login.member, "loginId": self.login.login });
        let url = format!("{SITE}/logout/2.0");
        let (token, json) = (Some(&self.token[..]), Some(body.to_string()));
        let request = Request { url: &url, token, json, answer_within: ANSWER_WITHIN };
        if let Err(problem) = http::ask(self.secured, request).await {
            tracing::warn!(event = "download.not_signed_out", %problem, "the session at NSE stays open until it ends");
        }
    }
}

fn said(bytes: Vec<u8>) -> Value {
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

/// The site writes them as a list, a number or a text, and the name of the field in two ways.
fn codes(said: &Value) -> Vec<i64> {
    let number = |v: &Value| v.as_i64().or_else(|| v.as_str()?.trim().parse().ok());
    match said.get("responseCode").or_else(|| said.get("reponseCode")).or_else(|| said.get("code")) {
        Some(Value::Array(all)) => all.iter().filter_map(number).collect(),
        Some(one) => number(one).into_iter().collect(),
        None => Vec::new(),
    }
}

/// Why there is no token. A site that is out of order has looked at no login, so it has refused none, and neither has what
/// stands before the site and answers with a page. A number that nobody knows counts as a refusal, because a few wrong
/// passwords lock the login.
fn refusal(status: StatusCode, said: &Value) -> Fault {
    let codes = codes(said);
    let is_one_of = |numbers: &[i64]| codes.iter().any(|c| numbers.contains(c));
    let why = describe(status, said);
    if is_one_of(&WRONG_LOGIN) {
        return Fault::Refused { why, is_wrong: true };
    }
    if status == StatusCode::OK && said.is_null() {
        return Fault::Broken("the site sends a page instead of an answer".into());
    }
    // the one status that is about the login
    let is_page = said.is_null() && status != StatusCode::UNAUTHORIZED;
    if is_page || is_one_of(&OUT_OF_ORDER) || codes.is_empty() && status.is_server_error() {
        return Fault::Broken(why);
    }
    Fault::Refused { why, is_wrong: false }
}

fn describe(status: StatusCode, said: &Value) -> String {
    let codes = codes(said);
    let meaning = |code: &i64| match code {
        701 => "member code, login or password is wrong",
        702 => "the login is closed",
        703 => "member code or login is wrong",
        704 => "the member may not use the site",
        956 => "too many wrong passwords",
        607 => "somebody else is signed in with this login",
        605 | 925 => "the site has a problem",
        802 | 803 => "the session has ended",
        _ => "",
    };
    match codes.iter().map(meaning).find(|m| !m.is_empty()) {
        Some(meaning) => format!("{meaning} ({})", codes[0]),
        None if codes.is_empty() => format!("the site says {}", status.as_u16()),
        None => format!("the site says {} with code {}", status.as_u16(), codes[0]),
    }
}

/// A value in the address, with everything but letters, digits and a few signs written as numbers.
fn in_address(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) => char::from(b).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

/// NSE wants the password encrypted block by block with the key that it has sent.
fn encrypted(password: &str, key: &str) -> Result<String, &'static str> {
    let key = STANDARD.decode(key).map_err(|_| "the key is not the one from NSE's e-mail")?;
    let key: [u8; 32] = key.try_into().map_err(|_| "the key is not the one from NSE's e-mail")?;
    Ok(STANDARD.encode(blocks(&key, password.as_bytes())))
}

/// The last block is filled up with bytes that say how many they are, and there is always at least one.
fn blocks(key: &[u8; 32], text: &[u8]) -> Vec<u8> {
    let fill = 16 - text.len() % 16;
    let mut out = text.to_vec();
    out.resize(text.len() + fill, fill as u8);
    let cipher = Aes256::new(&Array::from(*key));
    for block in out.as_chunks_mut::<16>().0 {
        let mut one = Array::from(*block);
        cipher.encrypt_block(&mut one);
        block.copy_from_slice(&one);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::made_up::{Exchanges, Folder, Shows, nse_login, nse_login_with};
    use super::*;

    fn bytes(hex: &str) -> Vec<u8> {
        (0..hex.len()).step_by(2).map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap()).collect()
    }

    #[test]
    fn the_password_is_encrypted_as_the_standard_says() {
        // FIPS-197, appendix C.3
        let key = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
        let key: [u8; 32] = bytes(key).try_into().unwrap();
        let out = blocks(&key, &bytes("00112233445566778899aabbccddeeff"));
        assert_eq!(out[..16], bytes("8ea2b7ca516745bfeafc49904b496089"));
        assert_eq!(out.len(), 32, "a full block is followed by one that only fills up");
        assert_eq!(blocks(&key, b"").len(), 16);
        // the same from openssl enc -aes-256-ecb
        assert_eq!(STANDARD.encode(blocks(&key, b"some text")), "jwu1ixVjJA8hGDWVVIuj/w==");
    }

    #[test]
    fn a_key_that_is_not_one_is_a_wrong_login() {
        assert!(encrypted("x", "not a key").is_err() && encrypted("x", "c2hvcnQ=").is_err());
    }

    fn read(text: &str) -> NseLogin {
        NseLogin::read(text).unwrap().unwrap()
    }

    #[tokio::test]
    async fn a_member_signs_in_fetches_and_signs_out() {
        let (exchanges, folder) = (Exchanges::open(Shows::Everything).await, Folder::new());
        let place = "www.connect2nse.com/extranet-api/common/file/download/2.0?segment=FO&folderPath=/Limit%20Files";
        exchanges.publish(&format!("{place}&filename=a.csv"), "x");
        let (secured, login) = (exchanges.secured(&folder.0), read(&nse_login()));
        let session = Session::sign_in(&secured, &login).await.unwrap();
        let to = folder.0.join("a.csv");
        assert_eq!(session.fetch("FO", "/Limit Files", "a.csv", &to).await, Ok(()));
        assert_eq!(std::fs::read(&to).unwrap(), b"x");
        let missing = session.fetch("FO", "/Limit Files", "b.csv", &to).await;
        assert_eq!(missing, Err(Fault::NotThere("the site says that there is no such file".into())));
        session.sign_out().await;
        let heard = exchanges.heard();
        assert!(heard[0].ends_with("/login/2.0") && heard[3].ends_with("/logout/2.0") && heard.len() == 4, "{heard:?}");
    }

    #[tokio::test]
    async fn r25_a_wrong_password_is_told_apart_from_a_site_with_a_problem() {
        let (exchanges, folder) = (Exchanges::open(Shows::Everything).await, Folder::new());
        let secured = exchanges.secured(&folder.0);
        let problem = Session::sign_in(&secured, &read(&nse_login_with("other"))).await.err().unwrap();
        let why = "member code, login or password is wrong (701)".to_string();
        assert_eq!(problem, Fault::Refused { why, is_wrong: true });

        // a number that nobody knows can be about the login, and too many tries would lock it
        let refused = |why: &str| Fault::Refused { why: why.into(), is_wrong: false };
        for (status, answer, expected) in [
            (200, r#"{"responseCode":[925]}"#, Fault::Broken("the site has a problem (925)".into())),
            (503, "", Fault::Broken("the site says 503".into())),
            (200, "<html>back soon</html>", Fault::Broken("the site sends a page instead of an answer".into())),
            (200, r#"{"responseCode":[607]}"#, refused("somebody else is signed in with this login (607)")),
            (200, r#"{"responseCode":[999]}"#, refused("the site says 200 with code 999")),
            (403, "<html>no programs</html>", Fault::Broken("the site says 403".into())),
            (429, "", Fault::Broken("the site says 429".into())),
            (401, "", refused("the site says 401")),
            (403, r#"{"responseCode":[999]}"#, refused("the site says 403 with code 999")),
        ] {
            exchanges.publish_as("www.connect2nse.com/extranet-api/login/2.0", status, "", answer);
            let problem = Session::sign_in(&secured, &read(&nse_login())).await.err().unwrap();
            assert_eq!(problem, expected, "{status} {answer}");
        }
    }

    #[test]
    fn codes_are_found_in_every_form_that_the_site_uses() {
        for text in [r#"{"responseCode":[701]}"#, r#"{"reponseCode":"701"}"#, r#"{"code":["701"]}"#] {
            assert_eq!(codes(&said(text.into())), [701], "{text}");
        }
        assert_eq!(
            describe(StatusCode::OK, &said(r#"{"responseCode":[956]}"#.into())),
            "too many wrong passwords (956)"
        );
        assert_eq!(describe(StatusCode::BAD_GATEWAY, &Value::Null), "the site says 502");
    }

    #[test]
    fn spaces_in_a_folder_are_written_as_numbers() {
        assert_eq!(in_address("/Limit Files"), "/Limit%20Files");
    }
}
