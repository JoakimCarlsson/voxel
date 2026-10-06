//! The `voxel` command line: the command table and its parser, the commands, the
//! output formats and the exit codes.
//!
//! Modules:
//!
//! - `command`: the command table, parsing, help, dispatch, addresses, the
//!   context a command runs in and the documents it opens
//! - `output`: values, results, exit codes and the output formats
//! - `ops`: the commands, one module per group of nouns

pub mod command;
pub mod ops;
pub mod output;
