use incidentrail::{analyze_bytes, engine::Config};

#[test]
fn normalized_tags_keep_origin_and_hide_sensitive_fields() {
    let data=br#"{"timestamp":1700000000,"service":"payments","environment":"prod","tags":["env:stage","version:2","dd.service:other","token:secret-sentinel","zone:ignored"],"account":"123456789012","hostname":"hiddenhost","dd.trace_id":"abc","dd.span_id":"def"}"#;
    let r = analyze_bytes("a.json", data, Config::default(), 10).unwrap();
    let e = &r.events[0];
    assert_eq!(e.tags["env"], "prod");
    assert_eq!(e.tags["service"], "payments");
    assert_eq!(e.tags["version"], "2");
    assert_eq!(e.tags["span_id"], "def");
    assert_eq!(e.trace_id, "abc");
    assert_eq!(e.tags["account"], e.account);
    assert!(!e.tags.contains_key("token"));
    let s = serde_json::to_string(&r).unwrap();
    for secret in ["secret-sentinel", "hiddenhost", "123456789012"] {
        assert!(!s.contains(secret), "{secret}")
    }
}
#[test]
fn embedded_fields_and_text() {
    let data=br#"{"events":[{"timestamp":1700000000000,"ingestionTime":1700000000005,"message":"{\"ddtags\":\"env:prod,service:orders,version:1.2\"}"}]}"#;
    let r = analyze_bytes("cw.json", data, Config::default(), 5).unwrap();
    let e = &r.events[0];
    assert_eq!(e.format, "cloudwatch");
    assert_eq!(e.tags["service"], "orders");
    assert_eq!(e.tags["cloud"], "aws");
    let r = analyze_bytes(
        "a.log",
        b"1700000000 env=dev version=v1 service=web\n",
        Config::default(),
        5,
    )
    .unwrap();
    assert_eq!(r.events[0].tags["env"], "dev");
}
