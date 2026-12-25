//! Loop rules - Formats Ruby while/until/for loops
//!
//! Handles:
//! - while loops: `while cond ... end`
//! - until loops: `until cond ... end`
//! - for loops: `for x in collection ... end`
//! - Postfix forms: `expr while/until cond`

use crate::ast::Node;
use crate::doc::{concat, hardline, text, Doc};
use crate::error::Result;
use crate::format::context::FormatContext;
use crate::format::registry::RuleRegistry;
use crate::format::rule::{
    find_statements, format_clause_body, format_leading_comments, format_trailing_comment,
    format_verbatim, format_verbatim_statement, ClauseEnd, FormatRule,
};

/// Rule for formatting while loops.
pub struct WhileRule;

/// Rule for formatting until loops.
pub struct UntilRule;

/// Rule for formatting for loops.
pub struct ForRule;

impl FormatRule for WhileRule {
    fn format(&self, node: &Node, ctx: &mut FormatContext, registry: &RuleRegistry) -> Result<Doc> {
        format_while_until(node, ctx, registry, "while ")
    }
}

impl FormatRule for UntilRule {
    fn format(&self, node: &Node, ctx: &mut FormatContext, registry: &RuleRegistry) -> Result<Doc> {
        format_while_until(node, ctx, registry, "until ")
    }
}

impl FormatRule for ForRule {
    fn format(&self, node: &Node, ctx: &mut FormatContext, registry: &RuleRegistry) -> Result<Doc> {
        // children: [index, collection, statements?]
        let [index, collection, rest @ ..] = node.children.as_slice() else {
            return Ok(format_verbatim_statement(node, ctx));
        };

        let header = vec![
            format_leading_comments(ctx, node.location.start_line),
            text("for "),
            format_verbatim(index, ctx),
            text(" in "),
            format_verbatim(collection, ctx),
        ];
        format_loop(
            header,
            collection.location.end_line,
            rest,
            node,
            ctx,
            registry,
        )
    }
}

/// Formats while/until loop
fn format_while_until(
    node: &Node,
    ctx: &mut FormatContext,
    registry: &RuleRegistry,
    keyword: &'static str,
) -> Result<Doc> {
    // children: [predicate, statements?]
    let Some((predicate, rest)) = node.children.split_first() else {
        return Ok(format_verbatim_statement(node, ctx));
    };

    // Modifier form: "statement while/until condition"
    let is_postfix = rest
        .first()
        .is_some_and(|body| body.location.start_offset < predicate.location.start_offset);
    if is_postfix {
        return Ok(format_verbatim_statement(node, ctx));
    }

    let header = vec![
        format_leading_comments(ctx, node.location.start_line),
        text(keyword),
        format_verbatim(predicate, ctx),
    ];
    format_loop(
        header,
        predicate.location.end_line,
        rest,
        node,
        ctx,
        registry,
    )
}

/// Completes a loop after its header: body and `end`
fn format_loop(
    mut docs: Vec<Doc>,
    header_line: usize,
    rest: &[Node],
    node: &Node,
    ctx: &mut FormatContext,
    registry: &RuleRegistry,
) -> Result<Doc> {
    let end_line = node.location.end_line;
    docs.push(format_clause_body(
        find_statements(rest),
        header_line,
        ClauseEnd::End { line: end_line },
        ctx,
        registry,
    )?);
    docs.push(hardline());
    docs.push(text("end"));
    docs.push(format_trailing_comment(ctx, end_line));
    Ok(concat(docs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{FormattingInfo, Location, NodeType};
    use crate::config::Config;
    use crate::doc::Printer;
    use std::collections::HashMap;

    fn make_while_node(
        children: Vec<Node>,
        start_line: usize,
        end_line: usize,
        start_offset: usize,
        end_offset: usize,
    ) -> Node {
        Node {
            node_type: NodeType::WhileNode,
            location: Location::new(start_line, 0, end_line, 3, start_offset, end_offset),
            children,
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        }
    }

    fn make_for_node(children: Vec<Node>, start_line: usize, end_line: usize) -> Node {
        Node {
            node_type: NodeType::ForNode,
            location: Location::new(start_line, 0, end_line, 3, 0, 50),
            children,
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        }
    }

    #[test]
    fn test_simple_while() {
        let config = Config::default();
        let source = "while true\n  puts 'loop'\nend";
        let mut ctx = FormatContext::new(&config, source);
        let registry = RuleRegistry::default_registry();

        // predicate: "true" at offset 6-10
        let predicate = Node {
            node_type: NodeType::TrueNode,
            location: Location::new(1, 6, 1, 10, 6, 10),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        // body statements at offset 13-25
        let body = Node {
            node_type: NodeType::StatementsNode,
            location: Location::new(2, 2, 2, 14, 13, 25),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        let node = make_while_node(vec![predicate, body], 1, 3, 0, 29);
        ctx.collect_comments(&node);

        let rule = WhileRule;
        let doc = rule.format(&node, &mut ctx, &registry).unwrap();

        let mut printer = Printer::new(&config);
        let result = printer.print(&doc);

        assert!(result.contains("while true"));
        assert!(result.contains("end"));
    }

    #[test]
    fn test_simple_for() {
        let config = Config::default();
        let source = "for x in items\n  puts x\nend";
        let mut ctx = FormatContext::new(&config, source);
        let registry = RuleRegistry::default_registry();

        // index: "x" at offset 4-5
        let index = Node {
            node_type: NodeType::LocalVariableReadNode,
            location: Location::new(1, 4, 1, 5, 4, 5),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        // collection: "items" at offset 9-14
        let collection = Node {
            node_type: NodeType::LocalVariableReadNode,
            location: Location::new(1, 9, 1, 14, 9, 14),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        // body
        let body = Node {
            node_type: NodeType::StatementsNode,
            location: Location::new(2, 2, 2, 8, 17, 23),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        let node = make_for_node(vec![index, collection, body], 1, 3);
        ctx.collect_comments(&node);

        let rule = ForRule;
        let doc = rule.format(&node, &mut ctx, &registry).unwrap();

        let mut printer = Printer::new(&config);
        let result = printer.print(&doc);

        assert!(result.contains("for x in items"));
        assert!(result.contains("end"));
    }
}
