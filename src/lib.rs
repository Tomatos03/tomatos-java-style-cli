pub mod checker;
pub mod config;
pub mod diagnostic;
pub mod formatter;
pub mod javadoc;
pub mod project;

mod util;

pub use config::Config;
pub use formatter::{FormatError, FormatOutput, format_source};
