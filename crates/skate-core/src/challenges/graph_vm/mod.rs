//! Retail challenge state graphs run as data (research b1114, b830): a small Lua 5.1 bytecode interpreter for the
//! handler chunks as they are on the disc (lua_Number = f32, the 26 opcodes they use, no upvalues or varargs), the
//! library subset they call, host bindings by global name, and the graph runner.
//!
//! The VM semantics, `table.sort` (ltablib.c auxsort), `table.getn` (ltable.c luaH_getn and the array / hash sizing),
//! `string.format` (lstrlib.c) and number formatting are ported from Lua 5.1 (Copyright 1994-2012 Lua.org, PUC-Rio,
//! MIT license, https://www.lua.org/license.html).

pub mod chunk;
pub mod interp;
pub mod lib;
pub mod runner;
pub mod snapshot;
pub mod value;

#[cfg(test)]
mod tests;

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum VmError {
    /// The chunk bytes are not a retail-shaped Lua 5.1 chunk, or use something the VM does not run.
    Load(String),
    /// A script error (Lua's runtime errors, with the message Lua 5.1 would give where it has one).
    Runtime(String),
    /// The per-call instruction budget ran out.
    Budget,
    /// A global or table field was called that no binding provides.
    UnknownNative(String),
    /// A snapshot did not decode.
    Snapshot(String),
}

impl fmt::Display for VmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VmError::Load(m) => write!(f, "load: {m}"),
            VmError::Runtime(m) => write!(f, "runtime: {m}"),
            VmError::Budget => write!(f, "instruction budget exceeded"),
            VmError::UnknownNative(n) => write!(f, "unknown native '{n}'"),
            VmError::Snapshot(m) => write!(f, "snapshot: {m}"),
        }
    }
}

impl std::error::Error for VmError {}

pub(crate) fn rt<T>(msg: impl Into<String>) -> Result<T, VmError> {
    Err(VmError::Runtime(msg.into()))
}
