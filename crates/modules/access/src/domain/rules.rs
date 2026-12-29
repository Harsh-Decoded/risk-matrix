//! What may be typed for a user. The answers go to the person who typed it, next to the field.

const NAME_LENGTH: std::ops::RangeInclusive<usize> = 3..=32;
const DISPLAY_NAME_LENGTH: usize = 100;
const PASSWORD_LENGTH: std::ops::RangeInclusive<usize> = 8..=256;
const KINDS_NEEDED: usize = 3;
const CODES: usize = 5_000;
const CODE_LENGTH: usize = 40;

/// Something that was typed and cannot be used. `field` is where it was typed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{problem}")]
pub struct Refused {
    pub field: &'static str,
    pub problem: String,
}

pub fn refused(field: &'static str, problem: impl Into<String>) -> Refused {
    Refused { field, problem: problem.into() }
}

pub fn refuse<T>(field: &'static str, problem: impl Into<String>) -> Result<T, Refused> {
    Err(refused(field, problem))
}

/// The name as it is stored: small letters, without blanks around it.
pub fn user_name(typed: &str) -> Result<String, Refused> {
    let name = typed.trim().to_lowercase();
    if !NAME_LENGTH.contains(&name.chars().count()) {
        return refuse("username", "A user name has 3 to 32 characters.");
    }
    if !name.starts_with(|c: char| c.is_ascii_lowercase()) {
        return refuse("username", "A user name starts with a letter.");
    }
    if !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-')) {
        return refuse("username", "A user name has only letters, digits, dots, underlines and hyphens.");
    }
    Ok(name)
}

pub fn display_name(typed: &str) -> Result<String, Refused> {
    let name = typed.trim();
    if name.is_empty() {
        return refuse("display_name", "Type the name of the person.");
    }
    if name.chars().count() > DISPLAY_NAME_LENGTH {
        return refuse("display_name", format!("The name is longer than {DISPLAY_NAME_LENGTH} characters."));
    }
    Ok(name.into())
}

pub fn password(typed: &str) -> Result<(), Refused> {
    let length = typed.chars().count();
    if length < *PASSWORD_LENGTH.start() {
        return refuse("password", format!("A password has at least {} characters.", PASSWORD_LENGTH.start()));
    }
    if length > *PASSWORD_LENGTH.end() {
        return refuse("password", format!("A password has at most {} characters.", PASSWORD_LENGTH.end()));
    }
    let kinds: [fn(char) -> bool; 4] =
        [char::is_lowercase, char::is_uppercase, |c| c.is_ascii_digit(), |c| !c.is_alphanumeric()];
    if kinds.into_iter().filter(|kind| typed.chars().any(kind)).count() < KINDS_NEEDED {
        return refuse(
            "password",
            "A password needs three of these: small letters, capitals, digits, other characters.",
        );
    }
    Ok(())
}

/// Client codes as they are stored: capitals, each once, sorted.
pub fn client_codes(typed: &[String]) -> Result<Vec<String>, Refused> {
    let mut codes: Vec<String> =
        typed.iter().map(|code| code.trim().to_uppercase()).filter(|code| !code.is_empty()).collect();
    codes.sort();
    codes.dedup();
    if codes.len() > CODES {
        return refuse("codes", format!("A user can have at most {CODES} clients. For more, choose another role."));
    }
    match codes.iter().find(|code| code.len() > CODE_LENGTH || !code.chars().all(|c| c.is_ascii_graphic())) {
        Some(code) => {
            refuse("codes", format!("{} is not a client code.", code.chars().take(CODE_LENGTH).collect::<String>()))
        }
        None => Ok(codes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s1_a_user_name_is_stored_in_small_letters_and_starts_with_a_letter() {
        assert_eq!(user_name(" Risk.Desk-1 ").unwrap(), "risk.desk-1");
        for wrong in ["ab", "1desk", ".desk", "risk desk", "désk", &"x".repeat(33)] {
            assert_eq!(user_name(wrong).unwrap_err().field, "username", "{wrong}");
        }
        assert!(user_name(&"x".repeat(32)).is_ok());
    }

    #[test]
    fn s2_a_password_has_eight_characters_of_three_kinds() {
        for right in ["Abcdefg1", "abcdef1!", "ABCDEF1!", "Abcdefg!"] {
            assert_eq!(password(right), Ok(()), "{right}");
        }
        for wrong in ["Abcde1!", "abcdefgh", "abcdefg1", "ABCDEFG1", "12345678!"] {
            assert_eq!(password(wrong).unwrap_err().field, "password", "{wrong}");
        }
    }

    #[test]
    fn a_very_long_password_cannot_keep_the_server_busy() {
        assert!(password(&"Ab1!".repeat(65)).is_err());
    }

    #[test]
    fn a_person_needs_a_name_of_at_most_a_hundred_characters() {
        assert_eq!(display_name("  First User ").unwrap(), "First User");
        assert!(display_name("  ").is_err() && display_name(&"é".repeat(101)).is_err());
        assert!(display_name(&"é".repeat(100)).is_ok());
    }

    #[test]
    fn client_codes_are_capitals_and_stand_once() {
        let typed = [" c002", "C001", "", "c001 "].map(String::from);
        assert_eq!(client_codes(&typed).unwrap(), ["C001", "C002"]);
        assert!(client_codes(&["C 1".into()]).is_err());
    }
}
