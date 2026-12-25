//! IfRule and UnlessRule - Formats Ruby if/unless conditionals
//!
//! Handles:
//! - Normal if/unless: `if cond ... end`
//! - Postfix if/unless: `expr if cond`
//! - Ternary operator: `cond ? then_expr : else_expr`
//! - Inline then: `if cond then expr end`
//! - elsif/else chains

use crate::ast::{Node, NodeType};
use crate::doc::{concat, hardline, text, Doc};
use crate::error::Result;
use crate::format::context::FormatContext;
use crate::format::registry::RuleRegistry;
use crate::format::rule::{
    find_statements, format_clause_body, format_leading_comments, format_trailing_comment,
    format_verbatim, format_verbatim_statement, ClauseEnd, FormatRule,
};

/// Rule for formatting if conditionals.
pub struct IfRule;

/// Rule for formatting unless conditionals.
pub struct UnlessRule;

impl FormatRule for IfRule {
    fn format(&self, node: &Node, ctx: &mut FormatContext, registry: &RuleRegistry) -> Result<Doc> {
        format_conditional(node, ctx, registry, "if")
    }
}

impl FormatRule for UnlessRule {
    fn format(&self, node: &Node, ctx: &mut FormatContext, registry: &RuleRegistry) -> Result<Doc> {
        format_conditional(node, ctx, registry, "unless")
    }
}

/// The parts of an if/unless/elsif node.
///
/// Empty branches have no node at all, so a child's index does not tell which
/// branch it is: in `if a; else; b; end` the ElseNode directly follows the
/// predicate. Looking children up by type keeps such branches from being
/// mistaken for one another and dropped.
struct ConditionalParts<'a> {
    predicate: &'a Node,
    statements: Option<&'a Node>,
    /// The `else` clause, or an IfNode for `elsif`
    next_clause: Option<&'a Node>,
}

impl<'a> ConditionalParts<'a> {
    fn of(node: &'a Node) -> Option<Self> {
        let (predicate, branches) = node.children.split_first()?;
        Some(Self {
            predicate,
            statements: find_statements(branches),
            next_clause: branches
                .iter()
                .find(|c| matches!(c.node_type, NodeType::ElseNode | NodeType::IfNode)),
        })
    }
}

fn format_conditional(
    node: &Node,
    ctx: &mut FormatContext,
    registry: &RuleRegistry,
    keyword: &str,
) -> Result<Doc> {
    let Some(parts) = ConditionalParts::of(node) else {
        return Ok(format_verbatim_statement(node, ctx));
    };

    if let Some(statements) = parts.statements {
        if statements.location.start_offset < parts.predicate.location.start_offset {
            return Ok(format_postfix(
                node,
                statements,
                parts.predicate,
                ctx,
                keyword,
            ));
        }
    }

    if node.metadata.get("is_ternary").is_some_and(|v| v == "true") {
        return Ok(format_ternary(node, &parts, ctx));
    }

    let is_single_line = node.location.start_line == node.location.end_line;
    if is_single_line && parts.next_clause.is_none() {
        return Ok(format_inline_then(node, &parts, ctx, keyword));
    }

    format_normal(node, parts, ctx, registry, keyword)
}

/// Formats postfix if/unless: `statement if/unless condition`
fn format_postfix(
    node: &Node,
    statements: &Node,
    predicate: &Node,
    ctx: &mut FormatContext,
    keyword: &str,
) -> Doc {
    // A heredoc in the statement extends it over the heredoc's body, and with
    // it over the modifier, which sits on the opener line. The parts cannot
    // be emitted one after the other then.
    if statements.location.end_offset > predicate.location.start_offset {
        return format_verbatim_statement(node, ctx);
    }

    concat(vec![
        format_leading_comments(ctx, node.location.start_line),
        format_verbatim(statements, ctx),
        text(format!(" {keyword} ")),
        format_verbatim(predicate, ctx),
        format_trailing_comment(ctx, node.location.end_line),
    ])
}

/// Formats ternary operator: `cond ? then_expr : else_expr`
fn format_ternary(node: &Node, parts: &ConditionalParts, ctx: &mut FormatContext) -> Doc {
    let then_branch = parts.statements;
    let else_branch = parts
        .next_clause
        .and_then(|clause| find_statements(&clause.children));
    let (Some(then_branch), Some(else_branch)) = (then_branch, else_branch) else {
        return format_verbatim_statement(node, ctx);
    };

    // Joining the parts on one line would lose the comments between them, and
    // tear a heredoc's body from its opener.
    let has_comments = ctx.has_comments_in_range(node.location.start_line, node.location.end_line);
    let has_heredoc = parts.predicate.location.end_offset > then_branch.location.start_offset
        || then_branch.location.end_offset > else_branch.location.start_offset;
    if has_comments || has_heredoc {
        return format_verbatim_statement(node, ctx);
    }

    concat(vec![
        format_leading_comments(ctx, node.location.start_line),
        format_verbatim(parts.predicate, ctx),
        text(" ? "),
        format_verbatim(then_branch, ctx),
        text(" : "),
        format_verbatim(else_branch, ctx),
        format_trailing_comment(ctx, node.location.end_line),
    ])
}

/// Formats inline then style: `if cond then expr end`
fn format_inline_then(
    node: &Node,
    parts: &ConditionalParts,
    ctx: &mut FormatContext,
    keyword: &str,
) -> Doc {
    let mut docs = vec![
        format_leading_comments(ctx, node.location.start_line),
        text(format!("{keyword} ")),
        format_verbatim(parts.predicate, ctx),
        text(" then "),
    ];
    if let Some(statements) = parts.statements {
        docs.push(format_verbatim(statements, ctx));
        docs.push(text(" "));
    }
    docs.push(text("end"));
    docs.push(format_trailing_comment(ctx, node.location.end_line));
    concat(docs)
}

/// Formats normal if/unless with potential elsif/else clauses
fn format_normal<'a>(
    node: &'a Node,
    mut parts: ConditionalParts<'a>,
    ctx: &mut FormatContext,
    registry: &RuleRegistry,
    keyword: &str,
) -> Result<Doc> {
    let end_line = node.location.end_line;
    let mut docs: Vec<Doc> = vec![
        format_leading_comments(ctx, node.location.start_line),
        text(format!("{keyword} ")),
    ];

    loop {
        docs.push(format_verbatim(parts.predicate, ctx));
        docs.push(format_clause_body(
            parts.statements,
            parts.predicate.location.end_line,
            ClauseEnd::new(parts.next_clause, end_line),
            ctx,
            registry,
        )?);

        let Some(next_clause) = parts.next_clause else {
            break;
        };
        docs.push(hardline());
        docs.push(format_leading_comments(
            ctx,
            next_clause.location.start_line,
        ));

        match ConditionalParts::of(next_clause) {
            Some(elsif) if matches!(next_clause.node_type, NodeType::IfNode) => {
                docs.push(text("elsif "));
                parts = elsif;
            }
            _ => {
                docs.push(text("else"));
                docs.push(format_clause_body(
                    find_statements(&next_clause.children),
                    next_clause.location.start_line,
                    ClauseEnd::End { line: end_line },
                    ctx,
                    registry,
                )?);
                break;
            }
        }
    }

    docs.push(hardline());
    docs.push(text("end"));
    docs.push(format_trailing_comment(ctx, end_line));
    Ok(concat(docs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{FormattingInfo, Location};
    use crate::config::Config;
    use crate::doc::Printer;
    use std::collections::HashMap;

    fn make_if_node(
        children: Vec<Node>,
        metadata: HashMap<String, String>,
        start_line: usize,
        end_line: usize,
        start_offset: usize,
        end_offset: usize,
    ) -> Node {
        Node {
            node_type: NodeType::IfNode,
            location: Location::new(start_line, 0, end_line, 0, start_offset, end_offset),
            children,
            metadata,
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        }
    }

    fn make_predicate_node(start_offset: usize, end_offset: usize, start_line: usize) -> Node {
        Node {
            node_type: NodeType::CallNode,
            location: Location::new(start_line, 0, start_line, 0, start_offset, end_offset),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        }
    }

    fn make_statements_node(
        start_offset: usize,
        end_offset: usize,
        start_line: usize,
        end_line: usize,
    ) -> Node {
        Node {
            node_type: NodeType::StatementsNode,
            location: Location::new(start_line, 0, end_line, 0, start_offset, end_offset),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        }
    }

    #[test]
    fn test_simple_if() {
        let config = Config::default();
        let source = "if true\n  puts 'yes'\nend";
        let mut ctx = FormatContext::new(&config, source);
        let registry = RuleRegistry::default_registry();

        // predicate: "true" at offset 3-7
        let predicate = make_predicate_node(3, 7, 1);
        // statements: "puts 'yes'" at offset 10-20
        let statements = make_statements_node(10, 20, 2, 2);

        let node = make_if_node(vec![predicate, statements], HashMap::new(), 1, 3, 0, 24);
        ctx.collect_comments(&node);

        let rule = IfRule;
        let doc = rule.format(&node, &mut ctx, &registry).unwrap();

        let mut printer = Printer::new(&config);
        let result = printer.print(&doc);

        assert!(result.contains("if true"));
        assert!(result.contains("end"));
    }

    #[test]
    fn test_postfix_if() {
        let config = Config::default();
        let source = "puts 'yes' if true";
        let mut ctx = FormatContext::new(&config, source);
        let registry = RuleRegistry::default_registry();

        // For postfix: statements come before predicate in source
        // predicate: "true" at offset 14-18
        let predicate = make_predicate_node(14, 18, 1);
        // statements: "puts 'yes'" at offset 0-10
        let statements = make_statements_node(0, 10, 1, 1);

        let node = make_if_node(vec![predicate, statements], HashMap::new(), 1, 1, 0, 18);
        ctx.collect_comments(&node);

        let rule = IfRule;
        let doc = rule.format(&node, &mut ctx, &registry).unwrap();

        let mut printer = Printer::new(&config);
        let result = printer.print(&doc);

        assert!(result.contains("puts 'yes' if true"));
    }
}
