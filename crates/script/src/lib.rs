//! Script hosts. Pine, Luau and JavaScript/TypeScript run in process on
//! the shared [`host`], sandboxed, with a memory cap and a time budget
//! per bar. There is no external interpreter: a script never gets access
//! to the computer's files or network.

pub mod host;
pub mod inproc;
pub mod js;
pub mod luau;

pub use host::{ScriptError, SymInfo};
pub use inproc::{Compiled, ScriptStudy};
