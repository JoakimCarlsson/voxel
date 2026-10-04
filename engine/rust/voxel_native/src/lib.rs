//! The one static library the C++ engine links. It holds no logic of its own:
//! each Rust crate is exposed through a module of `ffi`, so the engine links a
//! single copy of the Rust runtime.

mod ffi;
