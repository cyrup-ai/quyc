//! Type definitions for HPACK Huffman compression

/// Huffman decoding entry for HPACK static table
#[derive(Clone, Copy, Debug)]
pub struct HuffmanEntry {
    /// Huffman code (left-aligned in 32-bit integer)
    pub code: u32,
    /// Number of bits in the code (5-30)
    pub length: u8,
    /// Decoded symbol (0-255)
    pub symbol: u8,
}

/// Pre-computed static trie for blazing-fast O(1) Huffman decoding
/// Zero allocation, compile-time generated from complete RFC 7541 table  
pub type TrieNode = (Option<u16>, Option<u16>, Option<u16>);
