//! Files that are open to everybody.

use std::path::Path;

use hyper::StatusCode;

use super::http::{self, Request};
use super::{Fault, LARGEST, Secured};

pub async fn fetch(secured: &Secured, url: &str, to: &Path) -> Result<(), Fault> {
    let answer = http::ask(secured, Request::get(url)).await?;
    if answer.status() != StatusCode::OK {
        return Err(http::no_file(answer.status()));
    }
    // a page about the missing file, or one that wants to know whether we are a person
    if http::is_page(&answer) {
        return Err(Fault::NotThere("the site sends a page instead".into()));
    }
    http::save(answer, to, LARGEST).await
}

#[cfg(test)]
mod tests {
    use super::super::made_up::{Exchanges, Folder, Shows};
    use super::*;

    #[tokio::test]
    async fn a_missing_file_a_page_and_a_fault_are_told_apart() {
        let (exchanges, folder) = (Exchanges::open(Shows::Everything).await, Folder::new());
        let secured = exchanges.secured(&folder.0);
        let fetch = async |path: &str| {
            let to = folder.0.join("file");
            fetch(&secured, &format!("https://www.bseindia.com/{path}"), &to).await.map(|()| std::fs::read(to).unwrap())
        };
        let large = vec![7; 3 << 20];
        exchanges.publish("www.bseindia.com/large", large.clone());
        assert_eq!(fetch("large").await, Ok(large));
        let there = |status| Err(Fault::NotThere(format!("the site does not give it ({status})")));
        assert_eq!(fetch("missing").await, there(404));
        exchanges.publish_as("www.bseindia.com/closed", 403, "text/html", "no programs");
        assert_eq!(fetch("closed").await, there(403));
        exchanges.publish_as(
            "www.bseindia.com/page",
            200,
            "text/html; charset=utf-8",
            "<html>are you a person?</html>",
        );
        assert_eq!(fetch("page").await, Err(Fault::NotThere("the site sends a page instead".into())));
        exchanges.publish_as("www.bseindia.com/ill", 503, "text/plain", "");
        assert_eq!(fetch("ill").await, Err(Fault::Broken("the site says 503".into())));
    }

    #[tokio::test]
    async fn another_address_is_followed_as_long_as_it_is_secured() {
        let (exchanges, folder) = (Exchanges::open(Shows::Everything).await, Folder::new());
        let (secured, to) = (exchanges.secured(&folder.0), folder.0.join("file"));
        let moved = |from: &str, to: &str| exchanges.publish_as(&format!("www.bseindia.com/{from}"), 302, "", to);
        moved("old", "/new");
        moved("open", "http://www.bseindia.com/new");
        moved("round", "/round");
        exchanges.publish("www.bseindia.com/new", "x");
        assert_eq!(fetch(&secured, "https://www.bseindia.com/old", &to).await, Ok(()));
        assert_eq!(std::fs::read(&to).unwrap(), b"x");
        for path in ["open", "round"] {
            let problem = fetch(&secured, &format!("https://www.bseindia.com/{path}"), &to).await.unwrap_err();
            assert!(matches!(&problem, Fault::Broken(why) if why.contains("it sends us")), "{problem}");
        }
    }
}
