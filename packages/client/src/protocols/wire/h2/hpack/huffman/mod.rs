//! HPACK Huffman compression implementation per RFC 7541

mod types;
mod tables;
mod decoder;

pub use decoder::huffman_decode;