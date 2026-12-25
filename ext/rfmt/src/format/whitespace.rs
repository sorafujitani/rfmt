//! Trailing whitespace removal that leaves string-like literals alone

use ruby_prism::{Node as PrismNode, Visit};

use crate::parser::literal_content_range;

/// Strips trailing spaces and tabs from every line of `code`, except where
/// they are the content of a string, heredoc, regexp or symbol literal:
/// removing them there would change what the program does.
pub(super) fn strip_trailing_whitespace(code: String) -> String {
    if !has_trailing_whitespace(&code) {
        return code;
    }

    let literals = literal_ranges(&code);
    let mut stripped = String::with_capacity(code.len());
    let mut offset = 0;
    for line in code.split_inclusive('\n') {
        let content = line.strip_suffix('\n').unwrap_or(line);
        let trimmed = content.trim_end_matches([' ', '\t']);
        let whitespace = offset + trimmed.len()..offset + content.len();

        // `literals` is disjoint and ascending: only the last range starting
        // before the whitespace ends can overlap it.
        let candidates = literals.partition_point(|&(start, _)| start < whitespace.end);
        let is_literal = candidates > 0 && literals[candidates - 1].1 > whitespace.start;

        stripped.push_str(if is_literal { content } else { trimmed });
        stripped.push_str(&line[content.len()..]);
        offset += line.len();
    }
    stripped
}

fn has_trailing_whitespace(code: &str) -> bool {
    code.lines().any(|line| line.ends_with([' ', '\t']))
}

/// Byte ranges of literal contents, merged where they nest.
fn literal_ranges(code: &str) -> Vec<(usize, usize)> {
    struct Collector(Vec<(usize, usize)>);

    impl<'pr> Visit<'pr> for Collector {
        fn visit_branch_node_enter(&mut self, node: PrismNode<'pr>) {
            self.0.extend(literal_content_range(&node));
        }

        fn visit_leaf_node_enter(&mut self, node: PrismNode<'pr>) {
            self.0.extend(literal_content_range(&node));
        }
    }

    let parse_result = ruby_prism::parse(code.as_bytes());
    let mut collector = Collector(Vec::new());
    collector.visit(&parse_result.node());

    let mut ranges = collector.0;
    ranges.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(ranges.len());
    for (start, end) in ranges {
        match merged.last_mut() {
            Some((_, last_end)) if start < *last_end => *last_end = end.max(*last_end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(code: &str) -> String {
        strip_trailing_whitespace(code.to_string())
    }

    #[test]
    fn strips_code_and_comment_lines() {
        assert_eq!(strip("foo  \n\t\nbar # c \n"), "foo\n\nbar # c\n");
    }

    #[test]
    fn keeps_whitespace_inside_literals() {
        for code in [
            "x = <<~A\n  foo  \n  \n  #{bar} \nA\n",
            "x = 'a \nb'\n",
            "x = \"a \n#{b} \n\"\n",
            "x = %w[a\\ \n b]\n",
            "x = /a \n b/x\n",
            "x = `a \n b`\n",
            "x = :\"a \n b\"\n",
        ] {
            assert_eq!(strip(code), code);
        }
    }

    #[test]
    fn strips_whitespace_right_after_a_literal() {
        assert_eq!(strip("foo('a',  \n    'b') \n"), "foo('a',\n    'b')\n");
        assert_eq!(strip("foo(<<~A)  \n  a\nA\n"), "foo(<<~A)\n  a\nA\n");
    }
}
