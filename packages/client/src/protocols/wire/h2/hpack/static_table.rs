//! HPACK static table implementation per RFC 7541

use std::collections::HashMap;

/// Get HPACK static table (partial implementation)
#[must_use]
pub fn get_hpack_static_table() -> HashMap<usize, (String, String)> {
    let mut table = HashMap::new();

    // HPACK static table entries (RFC 7541)
    table.insert(1, (":authority".to_string(), String::new()));
    table.insert(2, (":method".to_string(), "GET".to_string()));
    table.insert(3, (":method".to_string(), "POST".to_string()));
    table.insert(4, (":path".to_string(), "/".to_string()));
    table.insert(5, (":path".to_string(), "/index.html".to_string()));
    table.insert(6, (":scheme".to_string(), "http".to_string()));
    table.insert(7, (":scheme".to_string(), "https".to_string()));
    table.insert(8, (":status".to_string(), "200".to_string()));
    table.insert(9, (":status".to_string(), "204".to_string()));
    table.insert(10, (":status".to_string(), "206".to_string()));
    table.insert(11, (":status".to_string(), "304".to_string()));
    table.insert(12, (":status".to_string(), "400".to_string()));
    table.insert(13, (":status".to_string(), "404".to_string()));
    table.insert(14, (":status".to_string(), "500".to_string()));
    table.insert(15, ("accept-charset".to_string(), String::new()));
    table.insert(
        16,
        ("accept-encoding".to_string(), "gzip, deflate".to_string()),
    );
    table.insert(17, ("accept-language".to_string(), String::new()));
    table.insert(18, ("accept-ranges".to_string(), String::new()));
    table.insert(19, ("accept".to_string(), String::new()));
    table.insert(
        20,
        ("access-control-allow-origin".to_string(), String::new()),
    );
    table.insert(21, ("age".to_string(), String::new()));
    table.insert(22, ("allow".to_string(), String::new()));
    table.insert(23, ("authorization".to_string(), String::new()));
    table.insert(24, ("cache-control".to_string(), String::new()));
    table.insert(25, ("content-disposition".to_string(), String::new()));
    table.insert(26, ("content-encoding".to_string(), String::new()));
    table.insert(27, ("content-language".to_string(), String::new()));
    table.insert(28, ("content-length".to_string(), String::new()));
    table.insert(29, ("content-location".to_string(), String::new()));
    table.insert(30, ("content-range".to_string(), String::new()));
    table.insert(31, ("content-type".to_string(), String::new()));
    table.insert(32, ("cookie".to_string(), String::new()));
    table.insert(33, ("date".to_string(), String::new()));
    table.insert(34, ("etag".to_string(), String::new()));
    table.insert(35, ("expect".to_string(), String::new()));
    table.insert(36, ("expires".to_string(), String::new()));
    table.insert(37, ("from".to_string(), String::new()));
    table.insert(38, ("host".to_string(), String::new()));
    table.insert(39, ("if-match".to_string(), String::new()));
    table.insert(40, ("if-modified-since".to_string(), String::new()));
    table.insert(41, ("if-none-match".to_string(), String::new()));
    table.insert(42, ("if-range".to_string(), String::new()));
    table.insert(43, ("if-unmodified-since".to_string(), String::new()));
    table.insert(44, ("last-modified".to_string(), String::new()));
    table.insert(45, ("link".to_string(), String::new()));
    table.insert(46, ("location".to_string(), String::new()));
    table.insert(47, ("max-forwards".to_string(), String::new()));
    table.insert(48, ("proxy-authenticate".to_string(), String::new()));
    table.insert(49, ("proxy-authorization".to_string(), String::new()));
    table.insert(50, ("range".to_string(), String::new()));
    table.insert(51, ("referer".to_string(), String::new()));
    table.insert(52, ("refresh".to_string(), String::new()));
    table.insert(53, ("retry-after".to_string(), String::new()));
    table.insert(54, ("server".to_string(), String::new()));
    table.insert(55, ("set-cookie".to_string(), String::new()));
    table.insert(56, ("strict-transport-security".to_string(), String::new()));
    table.insert(57, ("transfer-encoding".to_string(), String::new()));
    table.insert(58, ("user-agent".to_string(), String::new()));
    table.insert(59, ("vary".to_string(), String::new()));
    table.insert(60, ("via".to_string(), String::new()));
    table.insert(61, ("www-authenticate".to_string(), String::new()));

    table
}
