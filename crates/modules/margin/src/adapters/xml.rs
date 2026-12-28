//! XML in small pieces: a file of many megabytes is walked through, and only one part at a time is held as a tree.

use quick_xml::Reader;
use quick_xml::events::{BytesRef, Event};
use reference::files::FileProblem;

/// An element with what is in it.
#[derive(Debug, Default)]
pub struct Node {
    pub name: String,
    /// Without the spaces around it.
    pub text: String,
    pub children: Vec<Node>,
}

impl Node {
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |c| c.name == name)
    }

    pub fn first(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }

    /// The text of the first child of this name. `None` when it is missing or empty.
    pub fn text_of(&self, name: &str) -> Option<&str> {
        self.first(name).map(|c| c.text.as_str()).filter(|t| !t.is_empty())
    }
}

/// Calls `found` with every element that `is_wanted` by its name, and with the line on which it ends. Elements inside a
/// wanted one belong to its tree.
pub fn walk(
    bytes: &[u8],
    is_wanted: impl Fn(&str) -> bool,
    mut found: impl FnMut(Node, u64),
) -> Result<(), FileProblem> {
    let mut reader = Reader::from_reader(bytes);
    let mut open: Vec<Node> = Vec::new();
    let mut lines = LineCounter { bytes, counted_to: 0, line: 1 };
    let mut depth = 0_usize;
    let mut has_element = false;
    loop {
        let event = reader.read_event().map_err(|e| FileProblem::Unreadable(e.to_string()))?;
        let (ended, is_empty) = match event {
            Event::Start(e) => {
                (depth, has_element) = (depth + 1, true);
                let name = e.name();
                if !open.is_empty() || is_wanted(name.as_ref()) {
                    open.push(Node { name: name.as_ref().to_string(), ..Node::default() });
                }
                continue;
            }
            Event::Empty(e) => {
                let name = e.name();
                has_element = true;
                (!open.is_empty() || is_wanted(name.as_ref()))
                    .then(|| open.push(Node { name: name.as_ref().to_string(), ..Node::default() }));
                (!open.is_empty(), true)
            }
            Event::End(_) => (!open.is_empty(), false),
            Event::Text(text) => {
                if let Some(node) = open.last_mut() {
                    node.text.push_str(text.as_ref().trim());
                }
                continue;
            }
            Event::GeneralRef(reference) => {
                if let Some(node) = open.last_mut() {
                    node.text.push_str(&character(&reference));
                }
                continue;
            }
            // a file that was cut off ends with elements still open
            Event::Eof if depth > 0 => return Err(FileProblem::Unreadable("it ends in the middle".into())),
            Event::Eof if !has_element => return Err(FileProblem::Empty),
            Event::Eof => return Ok(()),
            _ => continue,
        };
        depth -= usize::from(!is_empty);
        if !ended {
            continue;
        }
        let Some(node) = open.pop() else { continue };
        match open.last_mut() {
            Some(parent) => parent.children.push(node),
            None => found(node, lines.at(reader.buffer_position())),
        }
    }
}

/// `&amp;` and its like, which stand in names such as `M&M`.
fn character(reference: &BytesRef<'_>) -> String {
    if let Ok(Some(c)) = reference.resolve_char_ref() {
        return c.to_string();
    }
    match reference.as_ref() {
        "amp" => "&".into(),
        "lt" => "<".into(),
        "gt" => ">".into(),
        "quot" => "\"".into(),
        "apos" => "'".into(),
        other => format!("&{other};"),
    }
}

struct LineCounter<'b> {
    bytes: &'b [u8],
    counted_to: usize,
    line: u64,
}

impl LineCounter<'_> {
    fn at(&mut self, position: u64) -> u64 {
        let to = usize::try_from(position).unwrap_or(usize::MAX).min(self.bytes.len());
        self.line += self.bytes[self.counted_to..to].iter().filter(|b| **b == b'\n').count() as u64;
        self.counted_to = to;
        self.line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted(text: &str) -> Result<Vec<(Node, u64)>, FileProblem> {
        let mut out = Vec::new();
        walk(text.as_bytes(), |name| name == "part", |node, line| out.push((node, line)))?;
        Ok(out)
    }

    #[test]
    fn only_wanted_parts_are_given_with_all_that_is_in_them() {
        let text = "<file><other><a>1</a></other>\n<part><a> 2 </a><b/><part><a>3</a></part></part>\n<part/></file>";
        let parts = wanted(text).unwrap();
        assert_eq!(parts.len(), 2);
        let (first, line) = &parts[0];
        assert_eq!((first.text_of("a"), first.text_of("b"), first.text_of("c"), *line), (Some("2"), None, None, 2));
        assert_eq!(first.first("part").and_then(|p| p.text_of("a")), Some("3"));
        assert_eq!((parts[1].0.children.len(), parts[1].1), (0, 3));
    }

    #[test]
    fn names_with_special_characters_stay_whole() {
        let parts = wanted("<part><a>M&amp;M</a><b>L&#38;T</b></part>").unwrap();
        assert_eq!((parts[0].0.text_of("a"), parts[0].0.text_of("b")), (Some("M&M"), Some("L&T")));
    }

    #[test]
    fn e2_a_file_that_is_cut_off_or_is_no_xml_is_a_problem() {
        for bad in ["<file><part><a>1</a>", "<file><part></file>"] {
            assert!(matches!(wanted(bad), Err(FileProblem::Unreadable(_))), "{bad}");
        }
        for empty in ["", "no element"] {
            assert!(matches!(wanted(empty), Err(FileProblem::Empty)), "{empty}");
        }
    }
}
