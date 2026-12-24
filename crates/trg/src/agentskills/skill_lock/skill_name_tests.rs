use super::*;

fn sanitized(raw: &str) -> String {
    SkillName::sanitize(raw).as_str().to_string()
}

#[test]
fn sanitize_matches_the_reference_for_ascii_input() {
    let cases = [
        ("My Skill!", "my-skill"),
        ("  --Foo..Bar--  ", "foo..bar"),
        ("\u{c0}B", "b"),
        ("", "unnamed-skill"),
        ("!!!", "unnamed-skill"),
        ("___", "___"),
        ("..", "unnamed-skill"),
        ("a.b_c", "a.b_c"),
        ("../../etc/passwd", "etc-passwd"),
        ("UPPER_case-Name", "upper_case-name"),
        ("x/y\\z", "x-y-z"),
        ("Foo \u{65e5}\u{672c}", "foo"),
        ("\u{65e5}\u{672c}\u{8a9e}123", "123"),
    ];
    for (raw, expected) in cases {
        assert_eq!(sanitized(raw), expected, "sanitize({raw:?})");
    }
}

#[test]
fn sanitize_keeps_non_ascii_names_without_ascii_alphanumerics() {
    let cases = [
        ("A\u{301}", "\u{e1}"),
        ("e\u{301}", "\u{e9}"),
        ("\u{4ee3}\u{7801}\u{5ba1}\u{67e5}", "\u{4ee3}\u{7801}\u{5ba1}\u{67e5}"),
        (
            "\u{41f}\u{440}\u{438}\u{432}\u{435}\u{442} \u{43c}\u{438}\u{440}",
            "\u{43f}\u{440}\u{438}\u{432}\u{435}\u{442}-\u{43c}\u{438}\u{440}",
        ),
        ("\u{65e5}\u{672c}-", "\u{65e5}\u{672c}"),
        ("\u{301}abc", "abc"),
        ("\u{65e5}\u{301}\u{672c}", "\u{65e5}\u{301}\u{672c}"),
        (
            "\u{d55c}\u{ad6d}\u{c5b4} \u{c2a4}\u{d0a4}",
            "\u{d55c}\u{ad6d}\u{c5b4}-\u{c2a4}\u{d0a4}",
        ),
        ("\u{391}\u{3a3}", "\u{3b1}\u{3c2}"),
        ("-\u{65e5}", "\u{65e5}"),
    ];
    for (raw, expected) in cases {
        assert_eq!(sanitized(raw), expected, "sanitize({raw:?})");
    }
}

#[test]
fn sanitize_caps_the_name_at_255_bytes() {
    assert_eq!(sanitized(&"a".repeat(300)), "a".repeat(255), "ascii cap");
    assert_eq!(
        sanitized(&"\u{4ee3}".repeat(100)),
        "\u{4ee3}".repeat(85),
        "cjk cap on a character boundary"
    );
    let long_cjk = format!("{}\u{672c}", "\u{65e5}".repeat(85));
    assert_eq!(
        sanitized(&long_cjk),
        "\u{65e5}".repeat(85),
        "cap before the 86th character"
    );
    let long_with_mark = format!("{}e\u{301}", "\u{65e5}".repeat(84));
    assert_eq!(
        sanitized(&long_with_mark),
        format!("{}\u{e9}", "\u{65e5}".repeat(84)),
        "composed grapheme fits"
    );
}

#[test]
fn parse_accepts_only_sanitized_names() {
    assert_eq!(
        SkillName::parse("my-skill").unwrap().as_str(),
        "my-skill",
        "already sanitized"
    );
    assert!(SkillName::parse("My Skill").is_err(), "needs sanitizing");
    assert!(SkillName::parse("").is_err(), "empty is not sanitized");
}

#[test]
fn serde_round_trips_and_rejects_unsanitized_names() {
    let name = SkillName::parse("a.b").unwrap();
    let json = serde_json::to_string(&name).unwrap();
    assert_eq!(json, "\"a.b\"", "serializes as a plain string");
    assert_eq!(serde_json::from_str::<SkillName>(&json).unwrap(), name, "round trip");
    assert!(
        serde_json::from_str::<SkillName>("\"A B\"").is_err(),
        "rejects unsanitized"
    );
}
