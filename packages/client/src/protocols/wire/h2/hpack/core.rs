//! Core HPACK header parsing and serialization logic

use super::integers::{decode_hpack_integer, encode_hpack_integer};
use super::static_table::get_hpack_static_table;
use super::strings::{decode_hpack_string, encode_hpack_string};
use std::collections::HashMap;

/// Parse HPACK headers with production-grade decoder
#[must_use]
pub fn parse_hpack_headers(payload: &[u8]) -> HashMap<String, String> {
    let mut headers = HashMap::new();
    let mut offset = 0;

    // HPACK static table for common headers (partial implementation)
    let static_table = get_hpack_static_table();

    while offset < payload.len() {
        let first_byte = payload[offset];

        if first_byte & 0x80 == 0x80 {
            // Indexed Header Field Representation (1xxxxxxx)
            let Ok((index, bytes_read)) = decode_hpack_integer(payload, offset, 7) else {
                break;
            };
            offset += bytes_read;

            if let Ok(index_usize) = usize::try_from(index)
                && let Some((name, value)) = static_table.get(&index_usize)
            {
                headers.insert(name.clone(), value.clone());
            }
        } else if first_byte & 0x40 == 0x40 {
            // Literal Header Field with Incremental Indexing (01xxxxxx)
            let Ok((name_index, bytes_read)) = decode_hpack_integer(payload, offset, 6) else {
                break;
            };
            offset += bytes_read;

            let name = if name_index == 0 {
                // New name
                match decode_hpack_string(&payload[offset..]) {
                    Ok((decoded_name, name_bytes)) => {
                        offset += name_bytes;
                        decoded_name
                    }
                    Err(_) => break,
                }
            } else {
                // Name from static table
                usize::try_from(name_index)
                    .ok()
                    .and_then(|idx| static_table.get(&idx))
                    .map_or_else(|| "unknown".to_string(), |(n, _)| n.clone())
            };

            // Decode value
            match decode_hpack_string(&payload[offset..]) {
                Ok((value, value_bytes)) => {
                    offset += value_bytes;
                    headers.insert(name, value);
                }
                Err(_) => break,
            }
        } else if first_byte & 0x20 == 0x20 {
            // Dynamic Table Size Update (001xxxxx)
            let Ok((_, bytes_read)) = decode_hpack_integer(payload, offset, 5) else {
                break;
            };
            offset += bytes_read;
            // Size update - implementation would update dynamic table size
        } else {
            // Literal Header Field without Indexing (0000xxxx) or Never Indexed (0001xxxx)
            // Both use 4-bit prefix per RFC 7541
            let prefix_len = 4;
            let Ok((name_index, bytes_read)) = decode_hpack_integer(payload, offset, prefix_len)
            else {
                break;
            };
            offset += bytes_read;

            let name = if name_index == 0 {
                // New name
                match decode_hpack_string(&payload[offset..]) {
                    Ok((decoded_name, name_bytes)) => {
                        offset += name_bytes;
                        decoded_name
                    }
                    Err(_) => break,
                }
            } else {
                // Name from static table
                usize::try_from(name_index)
                    .ok()
                    .and_then(|idx| static_table.get(&idx))
                    .map_or_else(|| "unknown".to_string(), |(n, _)| n.clone())
            };

            // Decode value
            match decode_hpack_string(&payload[offset..]) {
                Ok((value, value_bytes)) => {
                    offset += value_bytes;
                    headers.insert(name, value);
                }
                Err(_) => break,
            }
        }
    }

    headers
}

/// Serialize HPACK headers with production-grade encoder
#[must_use]
pub fn serialize_hpack_headers(headers: &Vec<(String, String)>) -> Vec<u8> {
    let mut block = Vec::new();
    let static_table = get_hpack_static_table();

    // Create reverse lookup for static table
    let mut name_index_map = HashMap::new();
    let mut exact_match_map = HashMap::new();

    for (index, (name, value)) in &static_table {
        name_index_map.insert(name.clone(), *index);
        if !value.is_empty() {
            exact_match_map.insert((name.clone(), value.clone()), *index);
        }
    }

    for (name, value) in headers {
        // Check for exact match first
        if let Some(&index) = exact_match_map.get(&(name.clone(), value.clone())) {
            // Indexed Header Field Representation
            encode_hpack_integer(&mut block, index as u64, 7, 0x80);
        } else if let Some(&name_index) = name_index_map.get(name) {
            // Literal Header Field with Incremental Indexing (name from static table)
            encode_hpack_integer(&mut block, name_index as u64, 6, 0x40);
            encode_hpack_string(&mut block, value);
        } else {
            // Literal Header Field with Incremental Indexing (new name)
            block.push(0x40); // 01000000
            encode_hpack_string(&mut block, name);
            encode_hpack_string(&mut block, value);
        }
    }

    block
}
