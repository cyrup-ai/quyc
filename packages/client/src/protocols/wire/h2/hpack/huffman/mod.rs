//! HPACK Huffman compression implementation per RFC 7541

mod decoder;
mod tables;
mod types;

pub use decoder::huffman_decode;
