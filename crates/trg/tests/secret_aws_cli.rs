//! Validate the public AWS command boundary without touching a remote service.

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

fn command(dir: &Path) -> Command {
    let mut command = Command::cargo_bin("trg").expect("CLI");
    command
        .env_clear()
        .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
        .env("HOME", dir)
        .env("AWS_EC2_METADATA_DISABLED", "true")
        .env("AWS_CONFIG_FILE", dir.join("config"))
        .env("AWS_SHARED_CREDENTIALS_FILE", dir.join("credentials"))
        .env("TRG_CONFIG", dir.join("config.toml"))
        .arg("secret");
    command
}

fn setup() -> tempfile::TempDir {
    let temp = tempfile::tempdir().expect("temp");
    let dir = temp.path();
    fs::write(dir.join("config.toml"), CONFIG).expect("config");
    fs::write(dir.join("credentials"), "").expect("empty credentials");
    fs::write(dir.join("config"), "").expect("empty AWS profiles");
    let shim = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/op-stub.sh");
    std::os::unix::fs::symlink(shim, dir.join("op")).expect("stub");
    temp
}

const OTHER_REGION: &str = "arn:aws:secretsmanager:us-east-1:123456789012:secret:test-AbCd12";
const VAULT_FALLBACK: &str = r#"{ backend = "vault", ref = "op://Ops/deploy/TOKEN" }"#;

#[test]
fn reject_region_mismatch_before_stdin_primary_or_fallback_reads() {
    let temp = setup();
    let dir = temp.path();
    let fallback = format!(r#"{{ backend = "cloud", secret = "{OTHER_REGION}" }}"#);
    for args in [
        vec!["put", "--backend", "cloud", "--secret", OTHER_REGION],
        vec!["get", "--backend", "cloud", "--secret", OTHER_REGION],
        vec![
            "get",
            "--backend",
            "cloud",
            "--secret",
            OTHER_REGION,
            "--fallback",
            VAULT_FALLBACK,
        ],
        vec![
            "get",
            "--backend",
            "vault",
            "--ref",
            "op://Ops/deploy/TOKEN",
            "--fallback",
            &fallback,
        ],
    ] {
        let output = command(dir).args(args).output().expect("run CLI");
        assert!(!output.status.success(), "mismatch must fail");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("must use the same region"),
            "report region mismatch before processing empty stdin or fetching any secret"
        );
        assert!(!dir.join("op.argv").exists(), "no vault call");
    }
}

#[test]
fn missing_profile_stops_the_read_without_a_cli() {
    let temp = setup();
    let output = command(temp.path())
        .env("PATH", temp.path())
        .args([
            "get",
            "--backend",
            "cloud",
            "--secret",
            "arn:aws:secretsmanager:us-west-2:123456789012:secret:test-AbCd12",
        ])
        .output()
        .expect("run CLI");
    assert!(!output.status.success(), "missing profile must fail");
    assert!(output.stdout.is_empty(), "no secret returned");
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("could not read from"),
        "fail while resolving AWS credentials"
    );
}
