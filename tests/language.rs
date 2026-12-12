use incidentrail::{analyze_bytes, export::localized};
#[test]
fn language_keeps_original_text_and_evidence() {
    let r = analyze_bytes(
        "test.json",
        br#"{"timestamp":1700000000,"status":502,"message":"original <x> password=not4export"}"#,
        Default::default(),
        10,
    )
    .unwrap();
    for lang in ["ja", "en"] {
        for f in ["markdown", "postmortem", "html"] {
            let s = localized(&r, f, lang).unwrap();
            assert!(
                !s.contains("not4export") && s.contains("original"),
                "{f} {lang}"
            );
            if f == "html" {
                assert!(s.contains(&format!("$(\"language\").value=\"{lang}\"")));
                assert!(!s.contains("<x>"));
            } else {
                assert!(s.contains("#1"));
                assert_eq!(s.contains("Unknown"), lang == "en");
                assert_eq!(s.contains("不明"), lang == "ja");
            }
        }
    }
    assert!(localized(&r, "html", "invalid").is_err());
}
