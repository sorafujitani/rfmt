//! FormatRule trait and helper functions
//!
//! This module defines the core FormatRule trait that all formatting rules implement,
//! along with shared helper functions for common formatting patterns.

use crate::ast::{Node, NodeType};
use crate::doc::{
    align_current, concat, hardline, indent, leading_comment, literalline, text, trailing_comment,
    Doc,
};
use crate::error::Result;

use super::context::FormatContext;
use super::registry::RuleRegistry;

/// Trait for formatting rules.
///
/// Each rule handles a specific node type (or set of node types) and produces
/// a Doc IR representation of that node.
///
/// Rules are stateless and can be shared across multiple formatting contexts.
pub trait FormatRule: Send + Sync {
    /// Formats a node and returns the Doc IR.
    ///
    /// # Arguments
    /// * `node` - The AST node to format
    /// * `ctx` - The formatting context with source, config, and comment tracking
    /// * `registry` - The rule registry for recursive formatting
    ///
    /// # Returns
    /// A Doc IR representing the formatted node
    fn format(&self, node: &Node, ctx: &mut FormatContext, registry: &RuleRegistry) -> Result<Doc>;
}

/// Formats a child node by dispatching to the appropriate rule.
///
/// This is the primary way to recursively format child nodes within rules.
pub fn format_child(child: &Node, ctx: &mut FormatContext, registry: &RuleRegistry) -> Result<Doc> {
    let rule = registry.get_rule(&child.node_type);
    rule.format(child, ctx, registry)
}

/// Boxed rule type for dynamic dispatch.
pub type BoxedRule = Box<dyn FormatRule>;

/// Emits comments on their own lines, keeping the blank lines between them.
/// The last comment is followed by a line break only if `break_after_last`.
///
/// Returns the last source line the comments occupied, or `None` when
/// `indices` is empty.
fn push_comment_lines(
    docs: &mut Vec<Doc>,
    ctx: &mut FormatContext,
    indices: Vec<usize>,
    break_after_last: bool,
) -> Option<usize> {
    let mut last_end_line: Option<usize> = None;

    for (i, &idx) in indices.iter().enumerate() {
        let Some(comment) = ctx.get_comment(idx) else {
            continue;
        };
        if let Some(prev_end) = last_end_line {
            for _ in prev_end + 1..comment.location.start_line {
                docs.push(hardline());
            }
        }
        let break_after = break_after_last || i + 1 < indices.len();
        // An embdoc's slice includes the newline after `=end`; without the
        // trim it would double the line break added here.
        docs.push(leading_comment(comment.text.trim_end(), break_after));
        last_end_line = Some(comment.location.end_line);
    }

    ctx.mark_comments_emitted(indices);
    last_end_line
}

/// Formats leading comments before a given line.
///
/// This helper collects all unemitted comments that appear before the given line,
/// formats them with hardlines, and marks them as emitted.
///
/// # Arguments
/// * `ctx` - The formatting context
/// * `line` - The line number to get comments before
///
/// # Returns
/// A Doc containing all leading comments with proper line breaks
pub fn format_leading_comments(ctx: &mut FormatContext, line: usize) -> Doc {
    let indices: Vec<usize> = ctx.get_comment_indices_before(line).collect();
    let mut docs: Vec<Doc> = Vec::with_capacity(indices.len());

    // Add blank line after comments if there's a gap before the node
    if let Some(last_end) = push_comment_lines(&mut docs, ctx, indices, true) {
        if line > last_end + 1 {
            docs.push(hardline());
        }
    }

    concat(docs)
}

/// Formats a trailing comment on the same line.
///
/// # Arguments
/// * `ctx` - The formatting context
/// * `line` - The line number to get trailing comments for
///
/// # Returns
/// A Doc containing the trailing comment, or Empty if none
pub fn format_trailing_comment(ctx: &mut FormatContext, line: usize) -> Doc {
    // Collect indices while borrowing immutably
    let indices: Vec<usize> = ctx.get_trailing_comment_indices(line).collect();

    if indices.is_empty() {
        return Doc::Empty;
    }

    let mut docs: Vec<Doc> = Vec::with_capacity(indices.len());

    for &idx in &indices {
        if let Some(comment) = ctx.get_comment(idx) {
            docs.push(trailing_comment(comment.text.trim_end()));
        }
    }

    // Mark comments as emitted in batch
    ctx.mark_comments_emitted(indices);

    concat(docs)
}

/// Formats comments that appear before the `end` keyword of a construct.
///
/// This is used for comments inside class/module/def bodies that appear
/// on standalone lines before the closing `end`.
///
/// # Arguments
/// * `ctx` - The formatting context
/// * `start_line` - The start line of the construct
/// * `end_line` - The end line of the construct (where `end` appears)
///
/// # Returns
/// A Doc containing the formatted comments
pub fn format_comments_before_end(
    ctx: &mut FormatContext,
    start_line: usize,
    end_line: usize,
) -> Doc {
    let indices: Vec<usize> = ctx
        .get_comment_indices_in_range(start_line + 1, end_line)
        .filter(|&idx| {
            ctx.get_comment(idx)
                .is_some_and(|c| ctx.is_standalone_comment(c))
        })
        .collect();
    push_body_tail_comments(ctx, indices)
}

/// Emits standalone comments that follow a body's last statement, preceded by
/// a line break. The caller always writes its own line break before the next
/// keyword, so the last comment must not add one.
fn push_body_tail_comments(ctx: &mut FormatContext, indices: Vec<usize>) -> Doc {
    let Some(first_line) = indices
        .first()
        .and_then(|&idx| ctx.get_comment(idx))
        .map(|c| c.location.start_line)
    else {
        return Doc::Empty;
    };

    let mut docs: Vec<Doc> = vec![hardline()];
    // Preserve the blank line that separated the body's last content from
    // the first trailing comment. Without this, a construct like
    //
    //   def foo
    //     body
    //                          <- blank line
    //     # trailing annotation
    //   end
    //
    // collapses to `body\n# trailing annotation\nend`.
    if ctx.is_blank_line(first_line - 1) {
        docs.push(hardline());
    }
    push_comment_lines(&mut docs, ctx, indices, false);
    concat(docs)
}

/// The StatementsNode among a construct's children. An empty body has none, so
/// children must be told apart by type rather than by index.
pub fn find_statements(children: &[Node]) -> Option<&Node> {
    children
        .iter()
        .find(|c| matches!(c.node_type, NodeType::StatementsNode))
}

/// What follows a clause body (`if`/`else`/`when`/`rescue`/... body).
#[derive(Debug, Clone, Copy)]
pub enum ClauseEnd {
    /// Another clause of the same construct, at its keyword's position.
    Clause { line: usize, column: usize },
    /// The construct's closing `end`.
    End { line: usize },
}

impl ClauseEnd {
    /// The next clause if there is one, else the `end` on `end_line`.
    pub fn new(next_clause: Option<&Node>, end_line: usize) -> Self {
        match next_clause {
            Some(next) => Self::Clause {
                line: next.location.start_line,
                column: next.location.start_column,
            },
            None => Self::End { line: end_line },
        }
    }
}

/// Formats everything between a clause's header (`else`, `when 1`, ...) and
/// the next keyword: the header's trailing comment, the statements, and the
/// standalone comments after them. All but the first are indented one level.
///
/// A comment above the next clause may describe either clause. Its source
/// column decides: indented deeper than the keyword, it belongs to this body;
/// otherwise it is left for the next clause to emit as a leading comment.
///
/// # Arguments
/// * `statements` - The clause's StatementsNode; `None` for an empty body
/// * `header_line` - The last line of the clause's header
/// * `clause_end` - What comes after the body
pub fn format_clause_body(
    statements: Option<&Node>,
    header_line: usize,
    clause_end: ClauseEnd,
    ctx: &mut FormatContext,
    registry: &RuleRegistry,
) -> Result<Doc> {
    let mut docs: Vec<Doc> = vec![format_trailing_comment(ctx, header_line)];

    if let Some(statements) = statements {
        let body = format_statements(statements, ctx, registry)?;
        docs.push(indent(concat(vec![hardline(), body])));
    }

    let (next_line, keyword_column) = match clause_end {
        ClauseEnd::Clause { line, column } => (line, Some(column)),
        ClauseEnd::End { line } => (line, None),
    };
    let tail: Vec<usize> = ctx
        .get_comment_indices_in_range(header_line + 1, next_line)
        .take_while(|&idx| {
            ctx.get_comment(idx).is_some_and(|c| {
                ctx.is_standalone_comment(c)
                    && keyword_column.is_none_or(|column| c.location.start_column > column)
            })
        })
        .collect();
    docs.push(indent(push_body_tail_comments(ctx, tail)));

    Ok(concat(docs))
}

/// Emits a node's source text as-is, for parts of a construct that are not
/// reformatted (conditions, patterns). The text carries its own comments, so
/// those on lines before the last are marked as emitted; one on the last line
/// comes after the node and is left to the caller.
///
/// Prism's extent of a node with a heredoc argument includes the newline after
/// the terminator, which would double the caller's own line break: at most one
/// trailing newline is dropped. A full `trim_end` could also eat a blank line
/// that separates statements.
pub fn format_verbatim(node: &Node, ctx: &mut FormatContext) -> Doc {
    let Some(source_text) = ctx.extract_source(node) else {
        return Doc::Empty;
    };
    let doc = text(strip_one_trailing_newline(source_text));
    mark_comments_in_range_emitted(ctx, node.location.start_line, node.location.end_line);
    doc
}

/// Emits a whole statement as-is, with its leading and trailing comments.
pub fn format_verbatim_statement(node: &Node, ctx: &mut FormatContext) -> Doc {
    concat(vec![
        format_leading_comments(ctx, node.location.start_line),
        format_verbatim(node, ctx),
        format_trailing_comment(ctx, node.location.end_line),
    ])
}

/// Formats remaining comments at the end of the file.
///
/// This should be called after all nodes have been formatted to emit
/// any comments that weren't attached to specific nodes.
///
/// # Arguments
/// * `ctx` - The formatting context
/// * `last_code_line` - The last line of code, or `None` for a file that has
///   only comments
///
/// # Returns
/// A Doc containing all remaining comments
pub fn format_remaining_comments(ctx: &mut FormatContext, last_code_line: Option<usize>) -> Doc {
    let indices: Vec<usize> = ctx.get_remaining_comment_indices().collect();
    let Some(first_line) = indices
        .first()
        .and_then(|&idx| ctx.get_comment(idx))
        .map(|c| c.location.start_line)
    else {
        return Doc::Empty;
    };

    let mut docs: Vec<Doc> = Vec::with_capacity(indices.len() + 1);
    if let Some(last_code_line) = last_code_line {
        // At least one line break: an orphan comment from inside the code
        // must not be glued onto the output's last token (`end# comment`).
        for _ in 0..first_line.saturating_sub(last_code_line).max(1) {
            docs.push(hardline());
        }
    }
    push_comment_lines(&mut docs, ctx, indices, false);
    concat(docs)
}

/// Formats a statements node as a sequence of children with proper line spacing.
///
/// This is a shared helper used by multiple formatting rules (if_unless, case,
/// begin, call, loops) to format StatementsNode children consistently.
///
/// # Arguments
/// * `node` - The StatementsNode to format
/// * `ctx` - The formatting context
/// * `registry` - The rule registry for recursive formatting
///
/// # Returns
/// A Doc containing all statements with proper line breaks between them
pub fn format_statements(
    node: &Node,
    ctx: &mut FormatContext,
    registry: &RuleRegistry,
) -> Result<Doc> {
    if node.children.is_empty() {
        return Ok(Doc::Empty);
    }

    let mut docs: Vec<Doc> = Vec::with_capacity(node.children.len() * 2);

    for (i, child) in node.children.iter().enumerate() {
        let child_doc = format_child(child, ctx, registry)?;
        docs.push(child_doc);

        // Add newlines between statements. A pure line-number diff would add
        // a blank-line hardline whenever two consecutive statements sit on
        // lines that are more than 1 apart — but that gap may be occupied
        // by one or more standalone comments, each of which gets emitted as
        // a leading comment of the next statement and already supplies its
        // own line break. Subtract the lines consumed by comments so we
        // only preserve *actually* blank lines between statements.
        if let Some(next_child) = node.children.get(i + 1) {
            let current_end_line = child.location.end_line;
            let next_start_line = next_child.location.start_line;
            let line_diff = next_start_line.saturating_sub(current_end_line);

            docs.push(hardline());

            if line_diff > 1 {
                let comment_lines_in_gap: usize = ctx
                    .get_comment_indices_in_range(current_end_line + 1, next_start_line)
                    .filter_map(|idx| ctx.get_comment(idx))
                    .map(|c| c.location.end_line.saturating_sub(c.location.start_line) + 1)
                    .sum();
                // `line_diff - 1` is the count of lines strictly between the
                // two statements. Subtract comment-occupied lines to get the
                // count of truly blank lines.
                let blank_lines = line_diff
                    .saturating_sub(1)
                    .saturating_sub(comment_lines_in_gap);
                if blank_lines >= 1 {
                    docs.push(hardline());
                }
            }
        }
    }

    Ok(concat(docs))
}

/// Reformats a multiline method chain into a Doc that lets the printer own
/// line anchoring, so the output is independent of the statement's column
/// in the INPUT source (misindented input formats the same as clean input):
/// - The receiver prefix is printed first, then the remainder is wrapped in
///   `align_current(...)`, anchoring every continuation to the first call
///   operator column
/// - Receiver relationships come from CallNode source ranges, so dots inside
///   strings and arguments cannot be mistaken for the anchor
/// - Other lines at or beyond the original chain indent (multi-line
///   arguments of a chain call) keep their offset RELATIVE to the chain
///   lines, baked as leading spaces on top of the hardline anchor
/// - Heredoc body lines and shallower lines are emitted verbatim after a
///   `literalline` — for plain/dash heredocs the leading whitespace is
///   string content, so shifting it would change program semantics
///
/// Returns `None` when no transformation applies; callers fall back to the
/// verbatim source text.
pub fn reformat_chain_doc(node: &Node, source_text: &str, ctx: &FormatContext) -> Option<Doc> {
    let lines: Vec<&str> = source_text.lines().collect();
    if lines.len() <= 1 {
        return None;
    }

    // Skip reformatting when the first line opens a new scope (a `{` brace
    // lambda, a `do` block, or a `do |params|` block). The `.method` lines
    // that follow are chain continuations *inside the block body*, not of
    // the outer call — re-indenting them relative to the outer statement
    // collapses the nested chain one level to the left and breaks the
    // visual structure of the block body.
    //
    // This deliberately keeps the reformat conservative: a top-level
    // `User.active.where(...)` chain still reaches the first-operator
    // alignment path because line 1 ends with an identifier.
    let first_line = lines[0].trim_end();
    if first_line.ends_with('{') || first_line.ends_with(" do") || first_line.ends_with('|') {
        return None;
    }

    let is_literal_line = |i: usize| ctx.is_literal_line(node.location.start_line + i);

    // The original chain indent anchors the relative offsets of multi-line
    // argument lines; without any chain continuation line there is nothing
    // to reformat.
    let chain_indent = lines.iter().enumerate().skip(1).find_map(|(i, l)| {
        if is_literal_line(i) {
            return None;
        }
        let t = l.trim_start();
        if is_chain_continuation(t) {
            Some(l.len() - t.len())
        } else {
            None
        }
    })?;

    let range_start = node.location.start_offset;
    let range_end = range_start.checked_add(source_text.len())?;
    let (receiver_end, operator_start) =
        first_call_operator_anchor(node, source_text, range_start, range_end)?;
    let receiver_end = receiver_end.checked_sub(range_start)?;
    let operator_start = operator_start.checked_sub(range_start)?;
    if receiver_end > operator_start || operator_start >= source_text.len() {
        return None;
    }

    // AlignCurrent captures a column on the current output line. A receiver
    // that is itself multiline has no single stable anchor, so preserve that
    // uncommon shape verbatim.
    let receiver_prefix = source_text.get(..receiver_end)?;
    if receiver_prefix.contains('\n') || receiver_prefix.contains('\r') {
        return None;
    }

    let operator_line = source_text
        .get(..operator_start)?
        .bytes()
        .filter(|b| *b == b'\n')
        .count();
    let operator_text = source_text
        .get(operator_start..)?
        .lines()
        .next()?
        .trim_end();

    let mut aligned: Vec<Doc> = Vec::with_capacity((lines.len() - operator_line) * 2);
    if operator_line > 0 {
        aligned.push(hardline());
    }
    aligned.push(text(operator_text.to_string()));

    for (i, line) in lines.iter().enumerate().skip(operator_line + 1) {
        let body = line.trim_start();
        let indent_cols = line.len() - body.len();
        if is_literal_line(i) {
            aligned.push(literalline());
            aligned.push(text((*line).to_string()));
        } else if is_chain_continuation(body) {
            aligned.push(hardline());
            aligned.push(text(body.trim_end().to_string()));
        } else if !body.is_empty() && indent_cols >= chain_indent {
            // Multi-line arguments inside a chain call like `.select( … )`
            // move together with the chain lines they belong to.
            aligned.push(hardline());
            aligned.push(text(format!(
                "{}{}",
                " ".repeat(indent_cols - chain_indent),
                body.trim_end()
            )));
        } else {
            aligned.push(literalline());
            aligned.push(text((*line).to_string()));
        }
    }

    Some(concat(vec![
        text(receiver_prefix.to_string()),
        align_current(concat(aligned)),
    ]))
}

/// Appends content that belongs to the final chain call (notably a block) so
/// its internal line breaks inherit the same first-operator anchor.
pub fn append_to_chain_doc(chain_doc: Doc, suffix: Doc) -> Doc {
    match chain_doc {
        Doc::Concat(mut docs) => {
            if let Some(Doc::AlignCurrent(contents)) = docs.last_mut() {
                let aligned = std::mem::replace(contents, Box::new(Doc::Empty));
                **contents = concat(vec![*aligned, suffix]);
                Doc::Concat(docs)
            } else {
                concat(vec![Doc::Concat(docs), suffix])
            }
        }
        Doc::AlignCurrent(contents) => align_current(concat(vec![*contents, suffix])),
        other => concat(vec![other, suffix]),
    }
}

/// Finds the innermost receiver edge in a CallNode chain. A child is a
/// direct receiver only when the source immediately after that child's range
/// (ignoring whitespace) begins with `.` or `&.`.
fn first_call_operator_anchor(
    node: &Node,
    source_text: &str,
    range_start: usize,
    range_end: usize,
) -> Option<(usize, usize)> {
    if matches!(node.node_type, NodeType::CallNode) {
        let node_end = node.location.end_offset.min(range_end);
        for child in &node.children {
            let child_end = child.location.end_offset;
            if child_end < range_start || child_end >= node_end {
                continue;
            }
            let gap = source_text.get(child_end - range_start..node_end - range_start)?;
            let trimmed = gap.trim_start_matches([' ', '\t', '\r', '\n']);
            if is_chain_continuation(trimmed) {
                let operator_start = child_end + (gap.len() - trimmed.len());
                return first_call_operator_anchor(child, source_text, range_start, range_end)
                    .or(Some((child_end, operator_start)));
            }
        }
    }

    node.children.iter().find_map(|child| {
        if child.location.start_offset < range_start || child.location.end_offset > range_end {
            None
        } else {
            first_call_operator_anchor(child, source_text, range_start, range_end)
        }
    })
}

/// `reformat_chain_doc` with the shared fallback: verbatim source text,
/// stripped of one trailing newline. Comments inside are marked as emitted.
pub fn chain_doc_or_verbatim(node: &Node, ctx: &mut FormatContext) -> Doc {
    let chain_doc = ctx
        .extract_source(node)
        .and_then(|source_text| reformat_chain_doc(node, source_text, ctx));
    match chain_doc {
        Some(doc) => {
            mark_comments_in_range_emitted(ctx, node.location.start_line, node.location.end_line);
            doc
        }
        None => format_verbatim(node, ctx),
    }
}

fn is_chain_continuation(trimmed: &str) -> bool {
    trimmed.starts_with('.') || trimmed.starts_with("&.")
}

/// Removes at most one trailing `\n` (optionally preceded by a single `\r`)
/// from `s`. Spaces, tabs, and any additional preceding newlines are
/// preserved.
///
/// This is used by source-extracting rules (FallbackRule, CallRule,
/// VariableWriteRule) to strip the terminator-line newline that Prism
/// includes in node extents for constructs like
/// `foo(<<~HEREDOC)\n…\nHEREDOC\n`. A full `trim_end` would also eat any
/// blank separator line that happens to fall inside the node's range,
/// collapsing the spacing between consecutive statements.
pub fn strip_one_trailing_newline(s: &str) -> &str {
    if let Some(rest) = s.strip_suffix('\n') {
        rest.strip_suffix('\r').unwrap_or(rest)
    } else {
        s
    }
}

/// Marks comments within a line range as emitted.
///
/// This is used when source text is extracted directly, as any comments
/// within the extracted range are included in the output.
///
/// # Arguments
/// * `ctx` - The formatting context
/// * `start_line` - The start line of the range
/// * `end_line` - The end line of the range
pub fn mark_comments_in_range_emitted(ctx: &mut FormatContext, start_line: usize, end_line: usize) {
    let indices: Vec<usize> = ctx
        .get_comment_indices_in_range(start_line, end_line)
        .collect();
    ctx.mark_comments_emitted(indices);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{
        Comment, CommentPosition, CommentType, FormattingInfo, Location, Node, NodeType,
    };
    use crate::config::Config;
    use crate::parser::{NativeAdapter, RubyParser};
    use std::collections::HashMap;

    fn make_comment(text: &str, line: usize, start_offset: usize) -> Comment {
        Comment {
            text: text.to_string(),
            location: Location::new(
                line,
                0,
                line,
                text.len(),
                start_offset,
                start_offset + text.len(),
            ),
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

    #[test]
    fn test_format_leading_comments() {
        let config = Config::default();
        let source = "# comment\nclass Foo\nend";
        let mut ctx = FormatContext::new(&config, source);

        let comment = make_comment("# comment", 1, 0);
        let node = make_node_with_comments(vec![comment]);
        ctx.collect_comments(&node);

        let doc = format_leading_comments(&mut ctx, 5);
        assert!(!matches!(doc, Doc::Empty));
    }

    #[test]
    fn test_format_trailing_comment() {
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

        let doc = format_trailing_comment(&mut ctx, 1);
        assert!(!matches!(doc, Doc::Empty));
    }

    #[test]
    fn test_format_child() {
        let config = Config::default();
        let source = "puts 'hello'";
        let mut ctx = FormatContext::new(&config, source);
        let registry = RuleRegistry::default_registry();

        let node = Node {
            node_type: NodeType::CallNode,
            location: Location::new(1, 0, 1, 12, 0, 12),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        ctx.collect_comments(&node);

        let doc = format_child(&node, &mut ctx, &registry).unwrap();
        assert!(!matches!(doc, Doc::Empty));
    }

    fn print(doc: Doc) -> String {
        let config = Config::default();
        let mut printer = crate::doc::Printer::new(&config);
        printer.print(&doc)
    }

    /// Reformats the single statement in `source`, parsed for real so that
    /// receiver ranges and literal lines match what the formatter sees.
    fn reformat(source: &str) -> Option<String> {
        let ast = NativeAdapter::new().parse(source).unwrap();
        let config = Config::default();
        let mut ctx = FormatContext::new(&config, source);
        ctx.collect_comments(&ast);
        reformat_chain_doc(&ast.children[0], source, &ctx).map(print)
    }

    #[test]
    fn test_reformat_chain_doc_single_line() {
        let input = "foo.bar.baz";
        assert_eq!(reformat(input), None);
    }

    #[test]
    fn test_reformat_chain_doc_multiline_chain() {
        let input = "foo.bar\n                  .baz\n                  .qux";
        let output = reformat(input).unwrap();
        assert_eq!(output, "foo.bar\n   .baz\n   .qux\n");
    }

    #[test]
    fn test_reformat_chain_doc_safe_navigation() {
        let input = "foo&.bar\n                  &.baz";
        let output = reformat(input).unwrap();
        assert_eq!(output, "foo&.bar\n   &.baz\n");
    }

    #[test]
    fn test_reformat_chain_doc_no_chain() {
        let input = "foo(\n  arg1,\n  arg2\n)";
        assert_eq!(reformat(input), None);
    }

    #[test]
    fn test_reformat_chain_doc_independent_of_input_column() {
        // The doc carries no absolute indent: differently misindented
        // inputs of the same chain print identically.
        let aligned = "foo.bar\n                  .baz";
        let flush = "foo.bar\n.baz";
        let a = reformat(aligned).unwrap();
        let b = reformat(flush).unwrap();
        assert_eq!(a, b);
        assert_eq!(a, "foo.bar\n   .baz\n");
    }

    #[test]
    fn test_reformat_chain_doc_argument_lines_stay_relative_to_chain() {
        let input = "u = User.all\n      .select(\n        :id,\n      )\n      .to_a";
        let output = reformat(input).unwrap();
        assert_eq!(
            output,
            "u = User.all\n        .select(\n          :id,\n        )\n        .to_a\n"
        );
    }

    #[test]
    fn test_reformat_chain_doc_keeps_plain_heredoc_body_verbatim() {
        let input = "result = base\n      .where(<<SQL)\n        a = 1\nSQL\n      .order(:id)";
        let output = reformat(input).unwrap();
        assert_eq!(
            output,
            "result = base\n             .where(<<SQL)\n        a = 1\nSQL\n             .order(:id)\n"
        );
    }

    #[test]
    fn test_reformat_chain_doc_stacked_heredoc_openers() {
        let input = "r = base\n      .merge(<<-A, <<~\"B\")\n        one\n      A\n        two\n      B\n      .to_a";
        let output = reformat(input).unwrap();
        assert_eq!(
            output,
            "r = base\n        .merge(<<-A, <<~\"B\")\n        one\n      A\n        two\n      B\n        .to_a\n"
        );
    }

    #[test]
    fn test_reformat_chain_doc_keeps_multiline_string_verbatim() {
        let input = "User.where(\"a = 1\n    .b AND c = 2\")\n  .order(:id)";
        assert_eq!(
            reformat(input).unwrap(),
            "User.where(\"a = 1\n    .b AND c = 2\")\n    .order(:id)\n"
        );
    }
}
