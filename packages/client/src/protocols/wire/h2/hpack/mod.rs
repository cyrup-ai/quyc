//! HPACK header compression implementation for HTTP/2
//!
//! Production-grade HPACK encoding and decoding per RFC 7541.

mod core;
mod integers;
mod strings;
mod static_table;
mod huffman;

#[cfg(test)]
mod tests;

// Re-export public API to maintain backward compatibility
pub use core::{parse_hpack_headers, serialize_hpack_headers};
pub use integers::{decode_hpack_integer, encode_hpack_integer};
pub use strings::{decode_hpack_string, encode_hpack_string};
pub use static_table::get_hpack_static_table;