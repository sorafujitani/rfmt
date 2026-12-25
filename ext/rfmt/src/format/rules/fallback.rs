//! FallbackRule - Handles nodes without specific rules
//!
//! The fallback rule extracts source text directly, similar to the
//! existing Emitter's emit_generic function. This provides a safety
//! net for node types that haven't been implemented yet.

use crate::ast::Node;
use crate::doc::{concat, Doc};
use crate::error::Result;
use crate::format::context::FormatContext;
use crate::format::registry::RuleRegistry;
use crate::format::rule::{
    chain_doc_or_verbatim, format_leading_comments, format_trailing_comment, FormatRule,
};

/// Fallback rule that extracts source text directly.
///
/// This rule is used when no specific rule is registered for a node type.
/// It extracts the original source text and preserves it as-is, apart from
/// method chain alignment, handling leading and trailing comments.
pub struct FallbackRule;

impl FormatRule for FallbackRule {
    fn format(
        &self,
        node: &Node,
        ctx: &mut FormatContext,
        _registry: &RuleRegistry,
    ) -> Result<Doc> {
        Ok(concat(vec![
            format_leading_comments(ctx, node.location.start_line),
            chain_doc_or_verbatim(node, ctx),
            format_trailing_comment(ctx, node.location.end_line),
        ]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{FormattingInfo, Location, NodeType};
    use crate::config::Config;
    use std::collections::HashMap;

    #[test]
    fn test_fallback_extracts_source() {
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

        let rule = FallbackRule;
        let doc = rule.format(&node, &mut ctx, &registry).unwrap();

        // The doc should contain the source text
        assert!(matches!(doc, Doc::Text(s) if s == "puts 'hello'"));
    }

    #[test]
    fn test_fallback_handles_empty_source() {
        let config = Config::default();
        let source = "";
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

        let rule = FallbackRule;
        let doc = rule.format(&node, &mut ctx, &registry).unwrap();

        // Should handle gracefully
        assert!(matches!(doc, Doc::Empty));
    }
}
