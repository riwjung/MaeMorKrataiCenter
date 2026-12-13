use super::*;

#[test]
fn limiter_keys_canonicalize_mapped_ipv4_and_reject_missing_or_invalid_secret() {
    assert!(LimiterKey::parse_hex("").is_none());
    assert!(LimiterKey::parse_hex(&"00".repeat(32)).is_none());
    assert!(LimiterKey::parse_hex(&"xy".repeat(32)).is_none());
    let key = LimiterKey::parse_hex(&"11".repeat(32)).unwrap();
    let ip: IpAddr = "192.0.2.1".parse().unwrap();
    assert_eq!(
        key.for_ip(ip),
        key.for_ip("::ffff:192.0.2.1".parse().unwrap())
    );
    assert_ne!(key.for_ip(ip), key.for_ip("192.0.2.2".parse().unwrap()));
    assert_eq!(key.for_ip(ip).len(), 64);
}
