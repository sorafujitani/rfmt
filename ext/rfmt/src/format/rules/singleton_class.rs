//! SingletonClassRule - Formats Ruby singleton class definitions
//!
//! Handles singleton class definitions:
//! - `class << self ... end`
//! - `class << object ... end`

use crate::ast::Node;
use crate::doc::{concat, text, Doc};
use crate::error::Result;
use crate::format::context::FormatContext;
use crate::format::registry::RuleRegistry;
use crate::format::rule::{
    format_leading_comments, format_verbatim, format_verbatim_statement, FormatRule,
};

use super::body_end::format_body_and_end;

/// Rule for formatting singleton class definitions.
///
/// Handles `class << self` and `class << object` patterns.
pub struct SingletonClassRule;

impl FormatRule for SingletonClassRule {
    fn format(&self, node: &Node, ctx: &mut FormatContext, registry: &RuleRegistry) -> Result<Doc> {
        // children: [expression, body?]
        let Some(expression) = node.children.first() else {
            return Ok(format_verbatim_statement(node, ctx));
        };

        Ok(concat(vec![
            format_leading_comments(ctx, node.location.start_line),
            text("class << "),
            format_verbatim(expression, ctx),
            format_body_and_end(node, expression.location.end_line, ctx, registry)?,
        ]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{FormattingInfo, Location, NodeType};
    use crate::config::Config;
    use crate::doc::Printer;
    use std::collections::HashMap;

    fn make_singleton_class_node(children: Vec<Node>, start_line: usize, end_line: usize) -> Node {
        Node {
            node_type: NodeType::SingletonClassNode,
            location: Location::new(start_line, 0, end_line, 3, 0, 50),
            children,
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        }
    }

    fn make_self_node(line: usize, start_offset: usize) -> Node {
        Node {
            node_type: NodeType::SelfNode,
            location: Location::new(line, 9, line, 13, start_offset, start_offset + 4),
            children: Vec::new(),
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        }
    }

    #[test]
    fn test_simple_singleton_class() {
        let config = Config::default();
        let source = "class << self\nend";
        let mut ctx = FormatContext::new(&config, source);
        let registry = RuleRegistry::default_registry();

        let self_node = make_self_node(1, 9);
        let node = make_singleton_class_node(vec![self_node], 1, 2);
        ctx.collect_comments(&node);

        let rule = SingletonClassRule;
        let doc = rule.format(&node, &mut ctx, &registry).unwrap();

        let mut printer = Printer::new(&config);
        let result = printer.print(&doc);

        assert_eq!(result.trim(), "class << self\nend");
    }

    #[test]
    fn test_singleton_class_with_body() {
        let config = Config::default();
        let source = "class << self\n  def foo\n  end\nend";
        let mut ctx = FormatContext::new(&config, source);
        let registry = RuleRegistry::default_registry();

        let self_node = make_self_node(1, 9);
        let method_node = Node {
            node_type: NodeType::DefNode,
            location: Location::new(2, 2, 3, 5, 16, 28),
            children: Vec::new(),
            metadata: {
                let mut m = HashMap::new();
                m.insert("name".to_string(), "foo".to_string());
                m
            },
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        let statements_node = Node {
            node_type: NodeType::StatementsNode,
            location: Location::new(2, 2, 3, 5, 16, 28),
            children: vec![method_node],
            metadata: HashMap::new(),
            comments: Vec::new(),
            formatting: FormattingInfo::default(),
        };

        let node = make_singleton_class_node(vec![self_node, statements_node], 1, 4);
        ctx.collect_comments(&node);

        let rule = SingletonClassRule;
        let doc = rule.format(&node, &mut ctx, &registry).unwrap();

        let mut printer = Printer::new(&config);
        let result = printer.print(&doc);

        assert!(result.contains("class << self"));
        assert!(result.contains("def foo"));
        assert!(result.contains("end"));
    }
}
