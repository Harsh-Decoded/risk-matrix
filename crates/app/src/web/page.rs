use std::fmt::Write;

use kernel::{State, ist};

use crate::brand;
use crate::status::{Answer, started};

const HEAD: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="refresh" content="5"><title>{name} status</title><style>
:root { color-scheme: light dark; font: 15px/1.5 system-ui, sans-serif; }
body { max-width: 56rem; margin: 2rem auto; padding: 0 1rem; }
h1 { font-size: 1.4rem; } h2 { font-size: 1.1rem; margin: 1.6rem 0 .3rem; }
table { width: 100%; border-collapse: collapse; } td { padding: .35rem .5rem; border-top: 1px solid #8884; }
td:first-child { width: 6rem; font-weight: 600; } td:nth-child(2) { width: 13rem; } p { margin: 0; opacity: .75; }
.ok { color: #16803c; } .waiting { color: #4b6bb5; } .warning { color: #b45309; } .failed { color: #c81e1e; }
@media (prefers-color-scheme: dark) {
.ok { color: #4ade80; } .waiting { color: #93b4f5; } .warning { color: #fbbf24; } .failed { color: #f87171; } }
</style></head><body><h1>{name} status</h1>"#;

pub fn render(answers: &[Answer]) -> String {
    let mut out = HEAD.replace("{name}", &escape(brand::NAME));
    // writing to a string cannot fail
    let _ = write!(out, "<p>{} India time, refreshed every 5 seconds</p>", ist::now().strftime("%d %b %Y %H:%M:%S"));
    for (role, answer) in answers {
        let _ = write!(out, "<h2>{}</h2>", role.name());
        match answer {
            Ok(status) => {
                let _ = write!(out, "<p>{}</p><table>", escape(&started(status)));
                for c in &status.checks {
                    row(&mut out, c.state, &c.name, &c.detail);
                }
                out += "</table>";
            }
            Err(problem) => {
                out += "<table>";
                row(&mut out, State::Failed, "Program", problem);
                out += "</table>";
            }
        }
    }
    out + "</body></html>"
}

fn row(out: &mut String, state: State, name: &str, detail: &str) {
    let word = state.word();
    let _ =
        write!(out, r#"<tr><td class="{word}">{word}</td><td>{}</td><td>{}</td></tr>"#, escape(name), escape(detail));
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::Role;

    #[test]
    fn the_page_carries_the_name_from_the_brand_folder() {
        let html = render(&[]);
        assert!(!brand::NAME.is_empty() && !html.contains("{name}"));
        assert!(html.contains(&format!("<h1>{} status</h1>", escape(brand::NAME))));
    }

    #[test]
    fn texts_from_outside_cannot_become_page_code() {
        let html = render(&[(Role::Core, Err("<script>alert(1)</script>".into()))]);
        assert!(html.contains("&lt;script&gt;") && !html.contains("<script>"));
    }
}
