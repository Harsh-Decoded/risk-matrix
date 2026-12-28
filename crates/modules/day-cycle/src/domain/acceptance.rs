//! When a file is too odd to be believed.

/// How many lines a file had, and how many of them could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub lines: usize,
    pub good: usize,
    pub bad: usize,
}

/// Why the file should not be loaded without a person's word. `last_lines` is the size of the last file of its kind.
/// `every_line` is for a list that must be right as a whole.
pub fn doubt(size: Size, last_lines: Option<usize>, every_line: bool) -> Option<String> {
    let too_many = if every_line { size.bad > 0 } else { size.bad * 100 > size.lines };
    if too_many {
        return Some(format!("{} of its {} lines cannot be read", size.bad, size.lines));
    }
    match last_lines {
        Some(last) if size.lines * 2 < last => {
            Some(format!("it has {} lines, fewer than half of the {last} in the last file", size.lines))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(lines: usize, bad: usize) -> Size {
        Size { lines, good: lines - bad, bad }
    }

    #[test]
    fn more_than_one_line_in_a_hundred_that_cannot_be_read_is_too_many() {
        assert_eq!(doubt(size(200, 2), None, false), None);
        assert!(doubt(size(200, 3), None, false).unwrap().contains("3 of its 200 lines"));
        assert!(doubt(size(20, 1), None, false).is_some());
    }

    #[test]
    fn e2_one_line_that_cannot_be_read_is_too_many_where_every_line_counts() {
        assert_eq!(doubt(size(200, 0), None, true), None);
        assert!(doubt(size(200, 1), None, true).unwrap().contains("1 of its 200 lines"));
    }

    #[test]
    fn fewer_than_half_the_lines_of_the_last_file_are_too_few() {
        assert_eq!(doubt(size(50, 0), Some(100), false), None);
        assert!(doubt(size(49, 0), Some(100), false).is_some());
        assert_eq!(doubt(size(49, 0), None, false), None);
    }
}
