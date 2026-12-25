//! FormatContext - State management for formatting
//!
//! FormatContext encapsulates all state needed during formatting:
//! - Source code reference
//! - Configuration
//! - Comment tracking and emission
//! - Group ID generation for Doc IR

use crate::ast::{Comment, CommentType, Node};
use crate::config::Config;
use crate::parser::LITERAL_LINES_KEY;
use std::collections::BTreeMap;

/// Formatting context that manages state during AST traversal.
///
/// This struct is passed to FormatRules and provides access to:
/// - Source code for extraction
/// - Configuration settings
/// - Comment management (collection, emission tracking)
/// - Group ID generation for Doc IR
pub struct FormatContext<'a> {
    /// Reference to the configuration
    config: &'a Config,

    /// Reference to the source code
    source: &'a str,

    /// Source lines cached for efficient access
    source_lines: Vec<&'a str>,

    /// All comments collected from the AST
    all_comments: Vec<Comment>,

    /// Unemitted comment indices by start line. Emitting a comment removes it,
    /// so range lookups never rescan the comments above the current node;
    /// keeping them made formatting quadratic in the number of comments.
    pending_comments: BTreeMap<usize, Vec<usize>>,

    /// Disjoint, ascending, inclusive 1-based ranges of the lines that start
    /// inside a string-like literal
    literal_lines: Vec<(usize, usize)>,

    /// Counter for generating unique group IDs
    next_group_id: u32,
}

impl<'a> FormatContext<'a> {
    /// Creates a new FormatContext with the given configuration and source code.
    pub fn new(config: &'a Config, source: &'a str) -> Self {
        Self {
            config,
            source,
            source_lines: source.lines().collect(),
            all_comments: Vec::new(),
            pending_comments: BTreeMap::new(),
            literal_lines: Vec::new(),
            next_group_id: 0,
        }
    }

    /// Returns a reference to the configuration.
    pub fn config(&self) -> &Config {
        self.config
    }

    /// Returns a reference to the source code.
    pub fn source(&self) -> &str {
        self.source
    }

    /// Generates a new unique group ID for Doc IR.
    pub fn next_group_id(&mut self) -> u32 {
        let id = self.next_group_id;
        self.next_group_id += 1;
        id
    }

    /// Collects all comments from the AST recursively.
    pub fn collect_comments(&mut self, root: &Node) {
        self.all_comments.clear();
        self.pending_comments.clear();
        self.literal_lines = root
            .metadata
            .get(LITERAL_LINES_KEY)
            .map(|encoded| decode_line_ranges(encoded))
            .unwrap_or_default();

        // Use iterative approach with stack to avoid deep recursion
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            // Reserve capacity hint based on typical comment count
            if self.all_comments.is_empty() && !node.comments.is_empty() {
                self.all_comments.reserve(node.comments.len() * 4);
            }
            self.all_comments.extend(node.comments.iter().cloned());
            // Process children in reverse order to maintain order when popping
            stack.extend(node.children.iter().rev());
        }

        self.build_comment_index();
    }

    /// Builds the comment index by start line for O(log n) range lookups.
    fn build_comment_index(&mut self) {
        for (idx, comment) in self.all_comments.iter().enumerate() {
            self.pending_comments
                .entry(comment.location.start_line)
                .or_default()
                .push(idx);
        }
    }

    /// Marks comments as emitted by their indices.
    pub fn mark_comments_emitted(&mut self, indices: impl IntoIterator<Item = usize>) {
        for idx in indices {
            let Some(comment) = self.all_comments.get(idx) else {
                continue;
            };
            let line = comment.location.start_line;
            if let Some(pending) = self.pending_comments.get_mut(&line) {
                pending.retain(|&pending_idx| pending_idx != idx);
                if pending.is_empty() {
                    self.pending_comments.remove(&line);
                }
            }
        }
    }

    /// True when the 1-based `line` starts inside a string-like literal, i.e.
    /// its leading whitespace is part of the program's data.
    pub fn is_literal_line(&self, line: usize) -> bool {
        let candidates = self
            .literal_lines
            .partition_point(|&(start, _)| start <= line);
        candidates > 0 && line <= self.literal_lines[candidates - 1].1
    }

    /// True when the 1-based `line` holds only whitespace.
    pub fn is_blank_line(&self, line: usize) -> bool {
        line.checked_sub(1)
            .and_then(|index| self.source_lines.get(index))
            .is_some_and(|text| text.trim().is_empty())
    }

    /// Extracts source text for a node.
    pub fn extract_source(&self, node: &Node) -> Option<&str> {
        self.source
            .get(node.location.start_offset..node.location.end_offset)
    }

    /// Checks if a comment is standalone (on its own line).
    pub fn is_standalone_comment(&self, comment: &Comment) -> bool {
        // `=begin` is only recognized at the start of a line.
        if matches!(comment.comment_type, CommentType::Block) {
            return true;
        }
        comment
            .location
            .start_line
            .checked_sub(1)
            .and_then(|index| self.source_lines.get(index))
            .and_then(|line| line.get(..comment.location.start_column))
            .is_some_and(|before| before.bytes().all(|b| b == b' ' || b == b'\t'))
    }

    /// Gets unemitted comments that end before the given line, by index.
    pub fn get_comment_indices_before(&self, line: usize) -> impl Iterator<Item = usize> + '_ {
        self.get_comment_indices_in_range(0, line)
    }

    /// Gets unemitted comments starting on a specific line, by index.
    pub fn get_trailing_comment_indices(&self, line: usize) -> impl Iterator<Item = usize> + '_ {
        self.pending_comments
            .get(&line)
            .into_iter()
            .flatten()
            .copied()
    }

    /// Gets unemitted comments within the line range [start_line, end_line).
    ///
    /// Empty when start_line >= end_line.
    pub fn get_comment_indices_in_range(
        &self,
        start_line: usize,
        end_line: usize,
    ) -> impl Iterator<Item = usize> + '_ {
        // `BTreeMap::range` panics on an inverted range.
        self.pending_comments
            .range(start_line..end_line.max(start_line))
            .flat_map(|(_, indices)| indices.iter().copied())
            .filter(move |&idx| self.all_comments[idx].location.end_line < end_line)
    }

    /// Checks if any unemitted comment lies in the line range [start_line, end_line).
    pub fn has_comments_in_range(&self, start_line: usize, end_line: usize) -> bool {
        self.get_comment_indices_in_range(start_line, end_line)
            .next()
            .is_some()
    }

    /// Gets all unemitted comments in source order, by index.
    pub fn get_remaining_comment_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.pending_comments.values().flatten().copied()
    }

    /// Gets a comment by index.
    #[inline]
    pub fn get_comment(&self, idx: usize) -> Option<&Comment> {
        self.all_comments.get(idx)
    }

    /// Gets the last line of code in the AST (excluding comments).
    pub fn find_last_code_line(ast: &Node) -> usize {
        let mut max_line = ast.location.end_line;
        let mut stack = vec![ast];

        while let Some(node) = stack.pop() {
            max_line = max_line.max(node.location.end_line);
            stack.extend(node.children.iter());
        }

        max_line
    }
}

/// Decodes `"2-9,4-5,12-12"` (ascending starts), merging overlaps: a literal
/// inside `#{...}` nests in its parent's range.
fn decode_line_ranges(encoded: &str) -> Vec<(usize, usize)> {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for range in encoded.split(',') {
        let Some((Ok(start), Ok(end))) = range
            .split_once('-')
            .map(|(start, end)| (start.parse::<usize>(), end.parse::<usize>()))
        else {
            continue;
        };
        match ranges.last_mut() {
            Some((_, last_end)) if start <= *last_end => *last_end = end.max(*last_end),
            _ => ranges.push((start, end)),
        }
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{CommentPosition, CommentType, FormattingInfo, Location, NodeType};
    use std::collections::HashMap;

    fn make_comment(text: &str, start_line: usize) -> Comment {
        Comment {
            text: text.to_string(),
            location: Location::new(start_line, 0, start_line, text.len(), 0, text.len()),
            comment_type: CommentType::Line,
            position: CommentPosition::Leading,
        }
    }

    fn make_node_with_comments(comments: Vec<Comment>) -> Node {
        Node {
            node_type: NodeType::ProgramNode,
            location: Location::new(1, 0, 10, 0, 0, 100),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments,
            formatting: FormattingInfo::default(),
        }
    }

    fn texts<'c>(ctx: &'c FormatContext, indices: impl Iterator<Item = usize>) -> Vec<&'c str> {
        indices
            .filter_map(|idx| ctx.get_comment(idx))
            .map(|c| c.text.as_str())
            .collect()
    }

    #[test]
    fn test_literal_lines_handles_nested_ranges() {
        let config = Config::default();
        let mut ctx = FormatContext::new(&config, "");
        let mut node = make_node_with_comments(Vec::new());
        node.metadata
            .insert(LITERAL_LINES_KEY.to_string(), "2-9,4-5,12-12".to_string());

        ctx.collect_comments(&node);

        let literal: Vec<usize> = (1..=13).filter(|&l| ctx.is_literal_line(l)).collect();
        assert_eq!(literal, [2, 3, 4, 5, 6, 7, 8, 9, 12]);
    }

    #[test]
    fn test_collect_comments() {
        let config = Config::default();
        let source = "# comment\nclass Foo\nend";
        let mut ctx = FormatContext::new(&config, source);

        let comment = make_comment("# comment", 1);
        let node = make_node_with_comments(vec![comment]);

        ctx.collect_comments(&node);

        assert_eq!(
            texts(&ctx, ctx.get_comment_indices_before(10)),
            ["# comment"]
        );
    }

    #[test]
    fn test_mark_comment_emitted() {
        let config = Config::default();
        let source = "# comment\ncode";
        let mut ctx = FormatContext::new(&config, source);

        let comment = make_comment("# comment", 1);
        let node = make_node_with_comments(vec![comment]);

        ctx.collect_comments(&node);

        assert_eq!(ctx.get_comment_indices_before(10).count(), 1);

        ctx.mark_comments_emitted([0]);

        assert_eq!(ctx.get_comment_indices_before(10).count(), 0);
        assert_eq!(ctx.get_trailing_comment_indices(1).count(), 0);
        assert_eq!(ctx.get_remaining_comment_indices().count(), 0);
    }

    #[test]
    fn test_get_comments_in_range() {
        let config = Config::default();
        let source = "# comment\ncode";
        let mut ctx = FormatContext::new(&config, source);

        let comment1 = make_comment("# comment 1", 2);
        let comment2 = make_comment("# comment 2", 5);
        let comment3 = make_comment("# comment 3", 8);
        let node = make_node_with_comments(vec![comment1, comment2, comment3]);

        ctx.collect_comments(&node);

        assert_eq!(
            texts(&ctx, ctx.get_comment_indices_in_range(3, 7)),
            ["# comment 2"]
        );
        assert_eq!(ctx.get_comment_indices_in_range(7, 3).count(), 0);
    }

    #[test]
    fn test_trailing_comments() {
        let config = Config::default();
        let source = "code # trailing";
        let mut ctx = FormatContext::new(&config, source);

        let comment = Comment {
            text: "# trailing".to_string(),
            location: Location::new(1, 5, 1, 15, 5, 15),
            comment_type: CommentType::Line,
            position: CommentPosition::Trailing,
        };
        let node = make_node_with_comments(vec![comment]);

        ctx.collect_comments(&node);

        assert_eq!(
            texts(&ctx, ctx.get_trailing_comment_indices(1)),
            ["# trailing"]
        );
    }

    #[test]
    fn test_next_group_id() {
        let config = Config::default();
        let source = "";
        let mut ctx = FormatContext::new(&config, source);

        assert_eq!(ctx.next_group_id(), 0);
        assert_eq!(ctx.next_group_id(), 1);
        assert_eq!(ctx.next_group_id(), 2);
    }

    #[test]
    fn test_extract_source() {
        let config = Config::default();
        let source = "class Foo\nend";
        let ctx = FormatContext::new(&config, source);

        let node = Node {
            node_type: NodeType::ClassNode,
            location: Location::new(1, 0, 2, 3, 0, 13),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        let extracted = ctx.extract_source(&node);
        assert_eq!(extracted, Some("class Foo\nend"));
    }
}
