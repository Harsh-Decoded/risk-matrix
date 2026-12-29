//! Passwords and session numbers. Both come from known libraries; nothing here is of our own making.

use std::fmt;
use std::sync::OnceLock;

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use sha2::{Digest, Sha256};

#[derive(Debug, thiserror::Error)]
#[error("the password could not be made safe to store: {0}")]
pub struct HashProblem(String);

/// The argon2id hash of a password, with a new salt. Takes some hundredths of a second on purpose.
pub fn hash_password(password: &str) -> Result<String, HashProblem> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|problem| HashProblem(problem.to_string()))
}

/// Whether the password is the right one. Without a user it takes just as long and is never right, so the time does not
/// tell which names exist.
pub fn is_right(password: &str, hash: Option<&str>) -> bool {
    static NOBODY: OnceLock<String> = OnceLock::new();
    let nobody = || NOBODY.get_or_init(|| hash_password("a user that does not exist").unwrap_or_default());
    let matches = PasswordHash::new(hash.unwrap_or_else(|| nobody()))
        .is_ok_and(|parsed| Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok());
    matches && hash.is_some()
}

/// The number in the browser's cookie. Who has it is signed in, so it is never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Token([u8; 32]);

impl Token {
    pub fn random() -> Result<Self, getrandom::Error> {
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes)?;
        Ok(Self(bytes))
    }

    /// From the cookie. `None` if it is not one of ours.
    pub fn read(text: &str) -> Option<Self> {
        let digits = text.as_bytes();
        if digits.len() != 64 {
            return None;
        }
        let digit = |c: u8| char::from(c).to_digit(16);
        let mut bytes = [0; 32];
        for (byte, pair) in bytes.iter_mut().zip(digits.as_chunks::<2>().0) {
            *byte = u8::try_from(digit(pair[0])? * 16 + digit(pair[1])?).ok()?;
        }
        Some(Self(bytes))
    }

    /// For the cookie, and for nothing else.
    pub fn reveal(&self) -> String {
        self.0.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// What the database knows of it.
    pub fn hash(&self) -> TokenHash {
        TokenHash(Sha256::digest(self.0).into())
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(hidden)")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TokenHash(pub(super) [u8; 32]);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s2_only_an_argon2id_hash_is_stored_and_each_has_its_own_salt() {
        let (one, two) = (hash_password("Abcdefg1").unwrap(), hash_password("Abcdefg1").unwrap());
        assert!(one.starts_with("$argon2id$") && one != two && !one.contains("Abcdefg1"));
        assert!(is_right("Abcdefg1", Some(&one)) && is_right("Abcdefg1", Some(&two)));
        assert!(!is_right("abcdefg1", Some(&one)));
    }

    #[test]
    fn s4_nobody_and_a_damaged_hash_have_no_right_password() {
        assert!(!is_right("a user that does not exist", None));
        assert!(!is_right("Abcdefg1", Some("damaged")));
    }

    #[test]
    fn s6_a_session_number_is_random_and_read_back_from_the_cookie() {
        let (one, two) = (Token::random().unwrap(), Token::random().unwrap());
        assert!(one != two && one.hash() != two.hash());
        assert_eq!(Token::read(&one.reveal()), Some(one.clone()));
        assert_ne!(one.hash().0, one.0);
        assert!(!format!("{one:?}").contains(&one.reveal()));
        for wrong in ["", "00", &"g".repeat(64), &"é".repeat(32), &"0".repeat(65)] {
            assert_eq!(Token::read(wrong), None, "{wrong}");
        }
    }
}
