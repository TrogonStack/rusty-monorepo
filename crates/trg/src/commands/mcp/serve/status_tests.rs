use super::{Check, Report};

fn check(name: &str, pass: bool) -> Check {
    Check {
        name: name.to_owned(),
        pass,
    }
}

#[test]
fn verbose_lines_become_checks() {
    let report = Report::parse(false, "serving fail\nprocess pass\n").expect("report");

    assert_eq!(
        report,
        Report {
            ready: false,
            checks: vec![check("serving", false), check("process", true)],
        }
    );
}

#[test]
fn lines_in_another_shape_are_skipped() {
    let report = Report::parse(true, "ok\nserving maybe\n\nserving pass").expect("report");

    assert_eq!(report.checks, vec![check("serving", true)]);
}

#[test]
fn a_body_with_no_check_is_not_the_gateway() {
    for body in ["<html>home</html>", "ok", "", "serving maybe"] {
        assert_eq!(Report::parse(true, body), None, "{body}");
    }
}
