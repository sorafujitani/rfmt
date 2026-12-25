//! CallRule - Formats Ruby method calls
//!
//! Handles:
//! - Simple calls: `foo.bar`
//! - Calls with blocks: `foo.bar do ... end` or `foo.bar { ... }`
//! - Method chains: `foo.bar.baz`

use crate::ast::{Node, NodeType};
use crate::doc::{concat, hardline, text, Doc};
use crate::error::Result;
use crate::format::context::FormatContext;
use crate::format::registry::RuleRegistry;
use crate::format::rule::{
    append_to_chain_doc, chain_doc_or_verbatim, format_clause_body, format_leading_comments,
    format_trailing_comment, format_verbatim, format_verbatim_statement,
    mark_comments_in_range_emitted, reformat_chain_doc, ClauseEnd, FormatRule,
};

use super::begin::format_begin_body;

/// Rule for formatting method calls.
pub struct CallRule;

/// Rule for formatting lambdas.
///
/// Lambda syntax is complex (-> vs lambda, {} vs do-end), so the source is
/// emitted as-is to preserve the original style.
pub struct LambdaRule;

impl FormatRule for CallRule {
    fn format(&self, node: &Node, ctx: &mut FormatContext, registry: &RuleRegistry) -> Result<Doc> {
        format_call(node, ctx, registry)
    }
}

impl FormatRule for LambdaRule {
    fn format(
        &self,
        node: &Node,
        ctx: &mut FormatContext,
        _registry: &RuleRegistry,
    ) -> Result<Doc> {
        Ok(format_verbatim_statement(node, ctx))
    }
}

/// Formats method call
fn format_call(node: &Node, ctx: &mut FormatContext, registry: &RuleRegistry) -> Result<Doc> {
    let start_line = node.location.start_line;

    let block = node
        .children
        .split_last()
        .filter(|(last, _)| matches!(last.node_type, NodeType::BlockNode));
    let Some((block, receiver_and_arguments)) = block else {
        return Ok(concat(vec![
            format_leading_comments(ctx, start_line),
            chain_doc_or_verbatim(node, ctx),
            format_trailing_comment(ctx, node.location.end_line),
        ]));
    };

    // The body of a heredoc argument lies inside the block, right after its
    // opening line, so call and block cannot be emitted one after the other.
    let block_start = block.location.start_offset;
    if receiver_and_arguments
        .iter()
        .any(|c| c.location.end_offset > block_start)
    {
        return Ok(format_verbatim_statement(node, ctx));
    }

    let leading = format_leading_comments(ctx, start_line);

    // Emit the call part (receiver.method(args)) from source with chain
    // reformatting.
    let call_text = ctx
        .source()
        .get(node.location.start_offset..block_start)
        .unwrap_or_default()
        .trim_end();
    let chain_doc = reformat_chain_doc(node, call_text, ctx);
    let call_doc = text(call_text);
    mark_comments_in_range_emitted(ctx, start_line, block.location.start_line);

    // For a multiline chain, keep the block inside the chain's AlignCurrent
    // region: its body is then one indent beyond the first operator and its
    // closing delimiter returns to that anchor.
    let block_doc = format_block(block, ctx, registry)?;
    let call_and_block = match chain_doc {
        Some(chain_doc) => append_to_chain_doc(chain_doc, block_doc),
        None => concat(vec![call_doc, block_doc]),
    };

    Ok(concat(vec![leading, call_and_block]))
}

/// Formats a block, with the space that separates it from its call.
/// Blocks keep their delimiters: `do...end` or `{...}`.
fn format_block(block: &Node, ctx: &mut FormatContext, registry: &RuleRegistry) -> Result<Doc> {
    let start_line = block.location.start_line;
    let end_line = block.location.end_line;

    let is_brace_block = ctx
        .extract_source(block)
        .is_some_and(|source_text| source_text.starts_with('{'));
    let (opener, closer) = if is_brace_block {
        (" {", "}")
    } else {
        (" do", "end")
    };

    // Inline brace blocks keep their inner spacing.
    if is_brace_block && start_line == end_line {
        return Ok(concat(vec![
            text(" "),
            format_verbatim(block, ctx),
            format_trailing_comment(ctx, end_line),
        ]));
    }

    let mut docs: Vec<Doc> = Vec::with_capacity(6);

    let (header, header_line) = format_block_header(block, opener, ctx);
    docs.push(header);

    let body = block.children.last();
    docs.push(match body {
        // Block with rescue/else/ensure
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
    });

    docs.push(hardline());
    docs.push(text(closer));
    docs.push(format_trailing_comment(ctx, end_line));
    Ok(concat(docs))
}

/// Formats a block's opening delimiter and `|parameters|`. Also returns the
/// last source line they occupy.
fn format_block_header(block: &Node, opener: &str, ctx: &mut FormatContext) -> (Doc, usize) {
    let start_line = block.location.start_line;
    let block_start = block.location.start_offset;
    let offset = |key: &str| block.metadata.get(key)?.parse::<usize>().ok();

    let header = offset("parameters_start_offset")
        .zip(offset("parameters_end_offset"))
        .and_then(|(start, end)| {
            let source = ctx.source();
            Some((source.get(start..end)?, source.get(block_start..end)?))
        });
    let Some((parameters, header_source)) = header else {
        return (text(opener), start_line);
    };

    let header_line = start_line + header_source.matches('\n').count();
    // `do # comment\n  |x|` and comments between parameters stay as written.
    let doc = if ctx.has_comments_in_range(start_line, header_line) {
        text(format!(" {header_source}"))
    } else {
        text(format!("{opener} {parameters}"))
    };
    mark_comments_in_range_emitted(ctx, start_line, header_line);
    (doc, header_line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{FormattingInfo, Location};
    use crate::config::Config;
    use crate::doc::Printer;
    use std::collections::HashMap;

    fn make_call_node(
        children: Vec<Node>,
        start_offset: usize,
        end_offset: usize,
        start_line: usize,
        end_line: usize,
    ) -> Node {
        Node {
            node_type: NodeType::CallNode,
            location: Location::new(start_line, 0, end_line, 0, start_offset, end_offset),
            children,
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        }
    }

    #[test]
    fn test_simple_call() {
        let config = Config::default();
        let source = "puts 'hello'";
        let mut ctx = FormatContext::new(&config, source);
        let registry = RuleRegistry::default_registry();

        let node = make_call_node(Vec::new(), 0, 12, 1, 1);
        ctx.collect_comments(&node);

        let rule = CallRule;
        let doc = rule.format(&node, &mut ctx, &registry).unwrap();

        let mut printer = Printer::new(&config);
        let result = printer.print(&doc);

        assert_eq!(result.trim(), "puts 'hello'");
    }

    #[test]
    fn test_call_with_do_block() {
        let config = Config::default();
        let source = "items.each do |item|\n  puts item\nend";
        let mut ctx = FormatContext::new(&config, source);
        let registry = RuleRegistry::default_registry();

        let block_body = Node {
            node_type: NodeType::StatementsNode,
            location: Location::new(2, 2, 2, 11, 23, 32),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        let block = Node {
            node_type: NodeType::BlockNode,
            location: Location::new(1, 11, 3, 3, 11, 36),
            children: vec![block_body],
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        let node = make_call_node(vec![block], 0, 36, 1, 3);
        ctx.collect_comments(&node);

        let rule = CallRule;
        let doc = rule.format(&node, &mut ctx, &registry).unwrap();

        let mut printer = Printer::new(&config);
        let result = printer.print(&doc);

        assert!(result.contains("items.each do"));
        assert!(result.contains("end"));
    }
}
