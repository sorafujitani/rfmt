//! BeginRule - Formats Ruby begin/rescue/ensure blocks
//!
//! Handles:
//! - Explicit begin...end blocks
//! - Implicit begin wrapping a def/class/block body with rescue/else/ensure

use crate::ast::{Node, NodeType};
use crate::doc::{concat, hardline, text, Doc};
use crate::error::Result;
use crate::format::context::FormatContext;
use crate::format::registry::RuleRegistry;
use crate::format::rule::{
    find_statements, format_clause_body, format_leading_comments, format_trailing_comment,
    format_verbatim_statement, mark_comments_in_range_emitted, ClauseEnd, FormatRule,
};

/// Rule for formatting begin/rescue/ensure blocks.
///
/// Rescue and ensure clauses have no rule of their own: they only make sense
/// together with the clause that follows them.
pub struct BeginRule;

impl FormatRule for BeginRule {
    fn format(&self, node: &Node, ctx: &mut FormatContext, registry: &RuleRegistry) -> Result<Doc> {
        if !has_begin_keyword(node) {
            return Ok(format_verbatim_statement(node, ctx));
        }

        let start_line = node.location.start_line;
        let end_line = node.location.end_line;
        Ok(concat(vec![
            format_leading_comments(ctx, start_line),
            text("begin"),
            format_begin_body(node, start_line, end_line, ctx, registry)?,
            hardline(),
            text("end"),
            format_trailing_comment(ctx, end_line),
        ]))
    }
}

/// False for the BeginNode prism wraps around the body of a def/class/block
/// that has rescue/else/ensure clauses. The source text cannot tell the two
/// apart, as such a body may itself start with a nested `begin`.
fn has_begin_keyword(node: &Node) -> bool {
    node.metadata.contains_key("has_begin_keyword")
}

/// Formats everything between the opening line and the closing `end`.
///
/// Body statements are indented while the rescue/else/ensure keywords stay at
/// the caller's indent level, so that they align with the opener.
///
/// # Arguments
/// * `header_line` - The last line of the opener (`begin`, `def foo`, ...)
/// * `end_line` - The line of the closing `end`
pub(crate) fn format_begin_body(
    node: &Node,
    header_line: usize,
    end_line: usize,
    ctx: &mut FormatContext,
    registry: &RuleRegistry,
) -> Result<Doc> {
    let clauses = collect_clauses(node);
    let mut docs: Vec<Doc> = Vec::with_capacity(clauses.len() * 5 + 1);

    docs.push(format_clause_body(
        find_statements(&node.children),
        header_line,
        ClauseEnd::new(clauses.first().copied(), end_line),
        ctx,
        registry,
    )?);

    for (i, clause) in clauses.iter().enumerate() {
        docs.push(hardline());
        docs.push(format_leading_comments(ctx, clause.location.start_line));

        let mut header_line = clause.location.start_line;
        match clause.node_type {
            NodeType::RescueNode => {
                docs.push(text("rescue"));
                let (declaration, last_line) = format_rescue_declaration(clause, ctx);
                docs.push(declaration);
                header_line = last_line;
            }
            NodeType::EnsureNode => docs.push(text("ensure")),
            _ => docs.push(text("else")),
        }

        docs.push(format_clause_body(
            find_statements(&clause.children),
            header_line,
            ClauseEnd::new(clauses.get(i + 1).copied(), end_line),
            ctx,
            registry,
        )?);
    }

    Ok(concat(docs))
}

/// The rescue/else/ensure clauses in source order. Prism nests each further
/// `rescue` inside the one before it.
fn collect_clauses(node: &Node) -> Vec<&Node> {
    let mut clauses: Vec<&Node> = Vec::new();
    for child in &node.children {
        match child.node_type {
            NodeType::RescueNode => {
                let mut next = Some(child);
                while let Some(rescue) = next {
                    clauses.push(rescue);
                    next = rescue
                        .children
                        .iter()
                        .find(|c| matches!(c.node_type, NodeType::RescueNode));
                }
            }
            NodeType::ElseNode | NodeType::EnsureNode => clauses.push(child),
            _ => {}
        }
    }
    clauses
}

/// Formats the exception list and variable of a rescue clause, with a leading
/// space. Also returns the last source line they occupy.
fn format_rescue_declaration(node: &Node, ctx: &mut FormatContext) -> (Doc, usize) {
    let start_line = node.location.start_line;
    let Some(last) = node
        .children
        .iter()
        .take_while(|c| !matches!(c.node_type, NodeType::StatementsNode | NodeType::RescueNode))
        .last()
    else {
        return (Doc::Empty, start_line);
    };

    let end_line = last.location.end_line;
    let keyword_end = node.location.start_offset + "rescue".len();
    let Some(source_text) = ctx.source().get(keyword_end..last.location.end_offset) else {
        return (Doc::Empty, start_line);
    };
    let source_text = source_text.trim();

    let has_comments = ctx.has_comments_in_range(start_line, end_line);
    let declaration = match join_continuation_lines(source_text) {
        Some(joined) if !has_comments => joined,
        _ => source_text.to_string(),
    };
    mark_comments_in_range_emitted(ctx, start_line, end_line);

    (text(format!(" {declaration}")), end_line)
}

/// Joins lines that end in `,` or `\\` into one. `None` if any other line
/// break is involved, whose removal might change the meaning.
fn join_continuation_lines(source_text: &str) -> Option<String> {
    let mut joined = String::with_capacity(source_text.len());
    let mut lines = source_text.lines().map(str::trim).peekable();
    while let Some(line) = lines.next() {
        if lines.peek().is_none() {
            joined.push_str(line);
        } else if let Some(line) = line.strip_suffix('\\') {
            joined.push_str(line.trim_end());
            joined.push(' ');
        } else if line.ends_with(',') {
            joined.push_str(line);
            joined.push(' ');
        } else {
            return None;
        }
    }
    Some(joined)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{FormattingInfo, Location};
    use crate::config::Config;
    use crate::doc::Printer;
    use std::collections::HashMap;

    fn make_begin_node(children: Vec<Node>, start_offset: usize, end_offset: usize) -> Node {
        Node {
            node_type: NodeType::BeginNode,
            location: Location::new(1, 0, 5, 3, start_offset, end_offset),
            children,
            metadata: HashMap::from([("has_begin_keyword".to_string(), "true".to_string())]),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        }
    }

    #[test]
    fn test_explicit_begin() {
        let config = Config::default();
        let source = "begin\n  puts 'hello'\nrescue\n  puts 'error'\nend";
        let mut ctx = FormatContext::new(&config, source);
        let registry = RuleRegistry::default_registry();

        let statements = Node {
            node_type: NodeType::StatementsNode,
            location: Location::new(2, 2, 2, 14, 8, 20),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        let rescue_body = Node {
            node_type: NodeType::StatementsNode,
            location: Location::new(4, 2, 4, 14, 30, 42),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        let rescue = Node {
            node_type: NodeType::RescueNode,
            location: Location::new(3, 0, 4, 14, 21, 42),
            children: vec![rescue_body],
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        let node = make_begin_node(vec![statements, rescue], 0, 46);
        ctx.collect_comments(&node);

        let rule = BeginRule;
        let doc = rule.format(&node, &mut ctx, &registry).unwrap();

        let mut printer = Printer::new(&config);
        let result = printer.print(&doc);

        assert!(result.contains("begin"));
        assert!(result.contains("rescue"));
        assert!(result.contains("end"));
    }
}
