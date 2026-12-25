use crate::ast::Node;
use crate::error::Result;

pub mod native_adapter;
pub mod prism_adapter;
pub use native_adapter::NativeAdapter;
pub(crate) use native_adapter::{literal_content_range, LITERAL_LINES_KEY};
pub use prism_adapter::PrismAdapter;

pub trait RubyParser: Send + Sync {
    fn parse(&self, source: &str) -> Result<Node>;
}
