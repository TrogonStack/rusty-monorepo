use crate::agentskills::settings::audit_exclusion::AuditExclusion;
use crate::agentskills::settings::exclude_pattern::ExcludePattern;

fn split(text: &str) -> Vec<String> {
    ExcludePattern::split(text)
}

#[test]
fn plain_commas_separate_patterns() {
    assert_eq!(split("a, b ,c"), ["a", "b", "c"]);
    assert!(split(" , ,").is_empty());
}

#[test]
fn commas_inside_braces_extglobs_and_classes_stay_put() {
    assert_eq!(split("{a,b},c"), ["{a,b}", "c"]);
    assert_eq!(split("@(a|b,c),d"), ["@(a|b,c)", "d"]);
    assert_eq!(split("[a,b],c"), ["[a,b]", "c"]);
    assert_eq!(split("[]a,],c"), ["[]a,]", "c"]);
    assert_eq!(split("[[:digit:],x],y"), ["[[:digit:],x]", "y"]);
    assert_eq!(split("a\\,b,c"), ["a\\,b", "c"]);
}

#[test]
fn an_unclosed_opener_is_literal() {
    assert_eq!(split("{a,b"), ["{a", "b"]);
}

#[test]
fn a_pattern_is_trimmed_and_never_empty() {
    assert_eq!(ExcludePattern::parse("  x ").unwrap().as_str(), "x");
    assert!(ExcludePattern::parse("   ").is_none());
}

#[test]
fn an_audit_entry_without_a_skill_covers_the_whole_repository() {
    let entry = AuditExclusion::parse(" Owner/Repo ").unwrap();
    assert!(entry.covers("owner/repo", None));
    assert!(entry.covers("OWNER/repo", Some("anything")));
    assert!(!entry.covers("owner/other", None));
}

#[test]
fn an_audit_entry_with_a_skill_covers_only_that_skill() {
    let entry = AuditExclusion::parse("o/r@Skill").unwrap();
    assert!(entry.covers("o/r", Some("skill")));
    assert!(!entry.covers("o/r", Some("other")));
    assert!(!entry.covers("o/r", None));
    let wildcard = AuditExclusion::parse("o/r@*").unwrap();
    assert!(wildcard.covers("o/r", Some("whatever")));
    assert!(!wildcard.covers("o/r", None));
}
