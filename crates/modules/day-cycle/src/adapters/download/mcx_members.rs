//! MCX's file server for its members. Its website is closed to programs.

use std::path::Path;

use super::ftps::Ftps;
use super::{Fault, Secured};
use crate::domain::logins::McxLogin;

pub struct Session<'a>(Ftps<'a>);

impl<'a> Session<'a> {
    pub async fn sign_in(secured: &'a Secured, login: &McxLogin) -> Result<Self, Fault> {
        Ok(Self(Ftps::sign_in(secured, &login.server, &login.user, &login.password).await?))
    }

    /// The names in a folder that fit a pattern with one star.
    pub async fn list(&mut self, folder: &str, pattern: &str) -> Result<Vec<String>, Fault> {
        let (before, after) = pattern.split_once('*').unwrap_or((pattern, ""));
        let mut names = self.0.list(folder).await?;
        names.retain(|n| n.len() >= before.len() + after.len() && n.starts_with(before) && n.ends_with(after));
        names.sort();
        Ok(names)
    }

    pub async fn fetch(&mut self, folder: &str, file: &str, to: &Path) -> Result<(), Fault> {
        self.0.fetch(&format!("{folder}/{file}"), to).await
    }

    pub async fn sign_out(self) {
        self.0.sign_out().await;
    }
}

#[cfg(test)]
mod tests {
    use super::super::made_up::{Exchanges, Folder, Shows, mcx_login, mcx_login_with};
    use super::*;

    #[tokio::test]
    async fn files_of_a_member_come_over_secured_connections() {
        let (exchanges, folder) = (Exchanges::open(Shows::OnlyItsOwn).await, Folder::new());
        let large = vec![7; 3 << 20];
        for (name, content) in [("a-01.spn", &large[..]), ("a-02.spn", b"x"), ("b.spn", b"x")] {
            exchanges.publish(&format!("Common/Some Folder/{name}"), content);
        }
        let (secured, login) = (exchanges.secured(&folder.0), McxLogin::read(&mcx_login()).unwrap().unwrap());
        let mut session = Session::sign_in(&secured, &login).await.unwrap();
        assert_eq!(session.list("Common/Some Folder", "a-*.spn").await.unwrap(), ["a-01.spn", "a-02.spn"]);
        assert_eq!(session.list("Common/Nowhere", "a-*.spn").await.unwrap(), [""; 0]);
        let to = folder.0.join("a");
        assert_eq!(session.fetch("Common/Some Folder", "a-01.spn", &to).await, Ok(()));
        assert_eq!(std::fs::read(&to).unwrap(), large);
        let missing = session.fetch("Common/Some Folder", "c.spn", &to).await;
        assert_eq!(missing, Err(Fault::NotThere("the server says 550".into())));
        session.sign_out().await;
        assert!(exchanges.heard().contains(&"PROT P".to_string()));
    }

    #[tokio::test]
    async fn a_file_that_breaks_off_is_a_fault_and_a_refused_sign_in_another() {
        let (exchanges, folder) = (Exchanges::open(Shows::Everything).await, Folder::new());
        exchanges.publish("Common/a", vec![7; 1000]);
        exchanges.breaks_off("Common/a");
        let (secured, login) = (exchanges.secured(&folder.0), McxLogin::read(&mcx_login()).unwrap().unwrap());
        let mut session = Session::sign_in(&secured, &login).await.unwrap();
        let problem = session.fetch("Common", "a", &folder.0.join("a")).await.unwrap_err();
        assert_eq!(problem.to_string(), "files.example: the server says 426 connection closed");
        session.sign_out().await;

        let login = McxLogin::read(&mcx_login_with("other")).unwrap().unwrap();
        let problem = Session::sign_in(&secured, &login).await.err().unwrap();
        assert_eq!(problem, Fault::Refused { why: "the server says 530 Login incorrect".into(), is_wrong: true });
    }

    #[tokio::test]
    async fn the_user_does_not_stand_in_what_the_server_is_told_to_have_said() {
        let (exchanges, folder) = (Exchanges::open(Shows::Everything).await, Folder::new());
        exchanges.refuses_with("530 User Desk cannot log in.");
        let (secured, login) = (exchanges.secured(&folder.0), McxLogin::read(&mcx_login_with("other")).unwrap());
        let problem = Session::sign_in(&secured, &login.unwrap()).await.err().unwrap();
        assert_eq!(problem.to_string(), "the sign-in was refused: the server says 530 User … cannot log in");
    }
}
