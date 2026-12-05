//! machine-log-toolkit-rs: read machine logs, compute control charts, rule hits, and capability.
//! Rust port of the Python project machine-log-toolkit. Standard library only.

pub mod attributes;
pub mod capability;
pub mod charts;
pub mod cli;
pub mod constants;
pub mod json;
pub mod num;
pub mod parsers;
pub mod rules;

/// An error with a rule code, for example BASE001 or ATT004.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolError {
    pub code: String,
    pub message: String,
}

impl ToolError {
    pub fn new(code: &str, message: String) -> ToolError {
        ToolError {
            code: code.to_string(),
            message,
        }
    }

    /// The text that the command line prints after "error: ".
    pub fn text(&self) -> String {
        format!("{} {}", self.code, self.message)
    }
}
