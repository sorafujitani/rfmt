//! CaseRule - Formats Ruby case expressions
//!
//! Handles:
//! - case/when: `case x when ... end`
//! - case/in: `case x in ... end` (pattern matching)

use crate::ast::{Node, NodeType};
use crate::doc::{concat, hardline, text, Doc};
use crate::error::Result;
use crate::format::context::FormatContext;
use crate::format::registry::RuleRegistry;
use crate::format::rule::{
    find_statements, format_clause_body, format_leading_comments, format_trailing_comment,
    format_verbatim, mark_comments_in_range_emitted, ClauseEnd, FormatRule,
};

/// Rule for formatting case expressions, with `when` or `in` clauses.
///
/// The clauses have no rule of their own: where a clause's body ends depends
/// on the clause that follows it.
pub struct CaseRule;

impl FormatRule for CaseRule {
    fn format(&self, node: &Node, ctx: &mut FormatContext, registry: &RuleRegistry) -> Result<Doc> {
        format_case(node, ctx, registry)
    }
}

fn is_case_clause(node: &Node) -> bool {
    matches!(
        node.node_type,
        NodeType::WhenNode | NodeType::InNode | NodeType::ElseNode
    )
}

/// Formats a case expression, for both `when` and `in` clauses
fn format_case(node: &Node, ctx: &mut FormatContext, registry: &RuleRegistry) -> Result<Doc> {
    let mut docs: Vec<Doc> = vec![
        format_leading_comments(ctx, node.location.start_line),
        text("case"),
    ];

    let predicate = node.children.first().filter(|c| !is_case_clause(c));
    let clauses: Vec<&Node> = node.children.iter().filter(|c| is_case_clause(c)).collect();

    let mut header_line = node.location.start_line;
    if let Some(predicate) = predicate {
        docs.push(text(" "));
        docs.push(format_verbatim(predicate, ctx));
        header_line = predicate.location.end_line;
    }
    // In `case a when 1 then b end # c` the comment belongs to the `end`.
    if clauses
        .first()
        .is_some_and(|clause| clause.location.start_line > header_line)
    {
        docs.push(format_trailing_comment(ctx, header_line));
    }

    for (i, clause) in clauses.iter().enumerate() {
        let clause_end = ClauseEnd::new(clauses.get(i + 1).copied(), node.location.end_line);
        docs.push(hardline());
        docs.push(format_case_clause(clause, clause_end, ctx, registry)?);
    }

    docs.push(hardline());
    docs.push(text("end"));
    docs.push(format_trailing_comment(ctx, node.location.end_line));
    Ok(concat(docs))
}

/// Formats a `when`, `in` or `else` clause
fn format_case_clause(
    node: &Node,
    clause_end: ClauseEnd,
    ctx: &mut FormatContext,
    registry: &RuleRegistry,
) -> Result<Doc> {
    let start_line = node.location.start_line;
    let statements = find_statements(&node.children);

    let mut docs: Vec<Doc> = vec![format_leading_comments(ctx, start_line)];

    if matches!(node.node_type, NodeType::ElseNode) {
        docs.push(text("else"));
        docs.push(format_clause_body(
            statements, start_line, clause_end, ctx, registry,
        )?);
        return Ok(concat(docs));
    }

    let conditions: Vec<&Node> = node
        .children
        .iter()
        .filter(|c| !matches!(c.node_type, NodeType::StatementsNode))
        .collect();
    let header_line = conditions
        .last()
        .map_or(start_line, |last| last.location.end_line);

    docs.push(text(if matches!(node.node_type, NodeType::InNode) {
        "in "
    } else {
        "when "
    }));
    docs.push(format_conditions(&conditions, start_line, header_line, ctx));

    // Inline style: `when X then Y`
    let is_single_line = start_line == node.location.end_line;
    match statements {
        Some(statements) if is_single_line => {
            docs.push(text(" then "));
            docs.push(format_verbatim(statements, ctx));
            docs.push(format_clause_body(
                None,
                header_line,
                clause_end,
                ctx,
                registry,
            )?);
        }
        _ => docs.push(format_clause_body(
            statements,
            header_line,
            clause_end,
            ctx,
            registry,
        )?),
    }

    Ok(concat(docs))
}

/// Joins a clause's conditions with commas on one line, unless comments
/// between them rule that out.
fn format_conditions(
    conditions: &[&Node],
    start_line: usize,
    end_line: usize,
    ctx: &mut FormatContext,
) -> Doc {
    let (Some(first), Some(last)) = (conditions.first(), conditions.last()) else {
        return Doc::Empty;
    };

    if ctx.has_comments_in_range(start_line, end_line) {
        let source_text = ctx
            .source()
            .get(first.location.start_offset..last.location.end_offset)
            .unwrap_or_default();
        let doc = text(source_text);
        mark_comments_in_range_emitted(ctx, start_line, end_line);
        return doc;
    }

    let mut docs: Vec<Doc> = Vec::with_capacity(conditions.len() * 2);
    for (i, condition) in conditions.iter().enumerate() {
        if i > 0 {
            docs.push(text(", "));
        }
        docs.push(format_verbatim(condition, ctx));
    }
    concat(docs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{FormattingInfo, Location};
    use crate::config::Config;
    use crate::doc::Printer;
    use std::collections::HashMap;

    fn make_case_node(children: Vec<Node>, start_line: usize, end_line: usize) -> Node {
        Node {
            node_type: NodeType::CaseNode,
            location: Location::new(start_line, 0, end_line, 3, 0, 50),
            children,
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        }
    }

    fn make_when_node(children: Vec<Node>, start_line: usize, end_line: usize) -> Node {
        Node {
            node_type: NodeType::WhenNode,
            location: Location::new(start_line, 0, end_line, 0, 0, 30),
            children,
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        }
    }

    #[test]
    fn test_simple_case() {
        let config = Config::default();
        let source = "case x\nwhen 1\n  puts 'one'\nend";
        let mut ctx = FormatContext::new(&config, source);
        let registry = RuleRegistry::default_registry();

        // predicate node
        let predicate = Node {
            node_type: NodeType::CallNode,
            location: Location::new(1, 5, 1, 6, 5, 6),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        // when node
        let when_cond = Node {
            node_type: NodeType::IntegerNode,
            location: Location::new(2, 5, 2, 6, 12, 13),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        let when_body = Node {
            node_type: NodeType::StatementsNode,
            location: Location::new(3, 2, 3, 13, 16, 27),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        let when_node = make_when_node(vec![when_cond, when_body], 2, 3);

        let node = make_case_node(vec![predicate, when_node], 1, 4);
        ctx.collect_comments(&node);

        let rule = CaseRule;
        let doc = rule.format(&node, &mut ctx, &registry).unwrap();

        let mut printer = Printer::new(&config);
        let result = printer.print(&doc);

        assert!(result.contains("case x"));
        assert!(result.contains("when 1"));
        assert!(result.contains("end"));
    }
}
