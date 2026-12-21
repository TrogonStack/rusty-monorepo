use super::{Check, Report};

fn check(name: &str, pass: bool) -> Check {
    Check {
        name: name.to_owned(),
        pass,
    }
}

#[test]
fn verbose_lines_become_checks() {
    let report = Report::parse(false, "serving fail\nprocess pass\n");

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
    let report = Report::parse(true, "ok\nserving maybe\n\nserving pass");

    assert_eq!(report.checks, vec![check("serving", true)]);
}
