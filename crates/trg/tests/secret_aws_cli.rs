//! Drive the mirror CLI with local stand-ins for both external tools.

use assert_cmd::cargo::CommandCargoExt;
use std::fs;
use std::path::Path;
use std::process::Command;

const CONFIG: &str = r#"
[secrets.backends.vault]
kind = "onepassword"
account = "my.1password.com"

[secrets.backends.cloud]
kind = "aws_secrets_manager"
profile = "testing"
region = "us-west-2"

[secrets.mirrors.token]
source = { backend = "vault", ref = "op://Ops/deploy/TOKEN" }
targets = [{ backend = "cloud", secret = "arn:aws:secretsmanager:us-west-2:123456789012:secret:test-AbCd12" }]
"#;

const OP: &str = r#"
printf '%s' '{"title":"deploy","vault":{"name":"Ops","id":"v1"},"category":"SECURE_NOTE","fields":[{"label":"TOKEN","type":"CONCEALED","value":"example-payload\n"}]}'
"#;

const AWS: &str = r#"
set -eu
arn=arn:aws:secretsmanager:us-west-2:123456789012:secret:test-AbCd12
version=0123456789abcdef0123456789abcdef
case " $* " in
  *" configure get cli_history "*) exit 1;;
  *" describe-secret "*)
    versions='{}'
    if [ -f "$0.written" ]; then versions="{\"$version\":[\"AWSCURRENT\"]}"; fi
    printf '{"ARN":"%s","LastChangedDate":1,"VersionIdsToStages":%s}' "$arn" "$versions";;
  *" put-secret-value "*)
    [ "$(cat; printf x)" = "$(printf 'example-payload\nx')" ]
    echo put >> "$0.written"
    printf '{"ARN":"%s","VersionId":"%s","VersionStages":["AWSCURRENT"]}' "$arn" "$version";;
  *" get-secret-value "*)
    value='example-payload\n'
    if [ -f "$0.mismatch" ]; then value='example-payload'; fi
    printf '{"ARN":"%s","VersionId":"%s","VersionStages":["AWSCURRENT"],"SecretString":"%s"}' "$arn" "$version" "$value";;
  *) exit 2;;
esac
"#;

fn run(dir: &Path, apply: bool, success: bool, expected: &str) {
    let mut command = Command::cargo_bin("trg").expect("CLI");
    command
        .env_clear()
        .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
        .env("HOME", dir)
        .env("TRG_CONFIG", dir.join("config.toml"))
        .args(["secret", "mirror"]);
    if apply {
        command.arg("apply");
    }
    let output = command.output().expect("run");
    let summary = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!summary.contains("example-payload"), "no payload in reports");
    assert_eq!(output.status.success(), success, "{summary}");
    assert!(summary.contains(expected), "{summary}");
}

#[test]
fn mirror_previews_writes_verifies_and_detects_newline_drift() {
    let temp = tempfile::tempdir().expect("temp");
    let dir = temp.path();
    fs::write(dir.join("config.toml"), CONFIG).expect("config");
    for (bin, body) in [("op", OP), ("aws", AWS)] {
        let shim = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/op-stub.sh");
        std::os::unix::fs::symlink(shim, dir.join(bin)).expect("stub");
        fs::write(dir.join(format!("{bin}.body")), body).expect("body");
    }
    let writes = dir.join("aws.body.written");
    run(dir, false, true, "1 would create");
    assert!(!writes.exists(), "preview must not write");
    run(dir, true, true, "1 created");
    run(dir, true, true, "1 up to date");
    fs::write(dir.join("aws.body.mismatch"), "").expect("simulate drift");
    run(dir, false, true, "1 would update");
    assert_eq!(
        fs::read_to_string(&writes).expect("writes"),
        "put\n",
        "only the first apply should write"
    );
    run(dir, true, false, "1 failed");
    fs::write(dir.join("op.body"), OP.replace("example-payload", r"example-payload\r")).expect("CRLF source");
    run(dir, false, false, "1 failed");
    assert!(
        !fs::read_to_string(dir.join("aws.argv"))
            .expect("argv")
            .contains("example-payload"),
        "no payload in argv"
    );
}
