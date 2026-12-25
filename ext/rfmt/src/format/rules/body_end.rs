//! Shared helpers for body-with-end constructs
//!
//! This module provides common formatting logic for Ruby constructs
//! that have a header, optional body, and `end` keyword (class, module, def).

use crate::ast::{Node, NodeType};
use crate::doc::{concat, hardline, text, Doc};
use crate::error::Result;
use crate::format::context::FormatContext;
use crate::format::registry::RuleRegistry;
use crate::format::rule::{
    format_clause_body, format_leading_comments, format_trailing_comment,
    format_verbatim_statement, mark_comments_in_range_emitted, ClauseEnd,
};

use super::begin::format_begin_body;

/// Configuration for formatting a body-with-end construct.
pub struct BodyEndConfig<'a> {
    /// The node being formatted
    pub node: &'a Node,
    /// The rebuilt header, including the keyword (`class Foo < Bar`)
    pub header: Doc,
    /// Where the header ends in the source, if it may span multiple lines
    pub header_end_offset: Option<usize>,
    /// Emit the header from source instead of `header`
    pub keep_header: bool,
}

/// Formats a body-with-end construct (class, module, def).
///
/// This handles the common pattern of:
/// 1. Leading comments
/// 2. Header line (keyword + name + optional extras)
/// 3. Trailing comment on header line
/// 4. Indented body
/// 5. Comments before end
/// 6. End keyword
/// 7. Trailing comment on end line
pub fn format_body_end(
    ctx: &mut FormatContext,
    registry: &RuleRegistry,
    config: BodyEndConfig,
) -> Result<Doc> {
    let node = config.node;
    let start_line = node.location.start_line;
    let start_offset = node.location.start_offset;

    // Single-line form: `def foo = expr` (endless), `def foo; body; end`,
    // `class Foo; end`, etc. Emit the source verbatim instead of forcing
    // a multi-line `def ... end` layout. This preserves Ruby 3+ endless
    // methods and the `Error < StandardError; end` exception-hierarchy
    // idiom that is pervasive in Rails code.
    if start_line == node.location.end_line {
        return Ok(format_verbatim_statement(node, ctx));
    }

    let mut docs: Vec<Doc> = vec![format_leading_comments(ctx, start_line)];

    let header_source = config
        .header_end_offset
        .and_then(|end| ctx.source().get(start_offset..end));
    let header_line = start_line + header_source.map_or(0, |s| s.matches('\n').count());

    // The rebuilt header has no room for comments between its parts
    // (`def foo(a, # first\n        b)`), so such headers stay as written.
    let keep_header = config.keep_header || ctx.has_comments_in_range(start_line, header_line);
    docs.push(match header_source {
        Some(source_text) if keep_header => text(source_text),
        _ => config.header,
    });
    mark_comments_in_range_emitted(ctx, start_line, header_line);

    docs.push(format_body_and_end(node, header_line, ctx, registry)?);
    Ok(concat(docs))
}

/// Formats the part of a construct after its header: the header's trailing
/// comment, the body, and `end` with its trailing comment.
pub(crate) fn format_body_and_end(
    node: &Node,
    header_line: usize,
    ctx: &mut FormatContext,
    registry: &RuleRegistry,
) -> Result<Doc> {
    let end_line = node.location.end_line;

    // The body is the last child, after name/superclass/parameter nodes. An
    // empty body has no node, so the last child's type has to be checked.
    let body = node.children.last();
    let body_doc = match body {
        Some(begin) if matches!(begin.node_type, NodeType::BeginNode) => {
            format_begin_body(begin, header_line, end_line, ctx, registry)?
        }
        _ => format_clause_body(
            body.filter(|b| matches!(b.node_type, NodeType::StatementsNode)),
            header_line,
            ClauseEnd::End { line: end_line },
            ctx,
            registry,
        )?,
    };

    Ok(concat(vec![
        body_doc,
        hardline(),
        text("end"),
        format_trailing_comment(ctx, end_line),
    ]))
}
