mod constants;
use constants::{POINTER_FILE, REUSE_DIR};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::budget::RunCaps;
use super::evals::EvalDirName;
use super::mocks::MOCK_CALLS_LOG_NAME;
use super::report::{EnvironmentPolicy, PermissionGrant, RunRecord, ScenarioKind, SkillStaging};
use super::runner::Runner;
use super::tool_grant::ToolGrant;

pub use super::prompt::PROMPT_CONTRACT_VERSION;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CacheKey(String);

impl CacheKey {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn from_input(input: &CacheKeyInput) -> Self {
        let json = serde_json::to_string(input).expect("CacheKeyInput serializes");
        Self(sha256_hex(&json))
    }
}

#[path = "cache_types/__type_1_fixturehash.rs"]
mod __type_1_fixturehash;
pub use self::__type_1_fixturehash::FixtureHash;

#[path = "cache_types/__type_2_runnerversion.rs"]
mod __type_2_runnerversion;
pub use self::__type_2_runnerversion::RunnerVersion;

#[path = "cache_types/__type_3_cachekeyinput.rs"]
mod __type_3_cachekeyinput;
pub use self::__type_3_cachekeyinput::CacheKeyInput;

#[path = "cache_types/__type_4_reusekeyinput.rs"]
mod __type_4_reusekeyinput;
pub use self::__type_4_reusekeyinput::ReuseKeyInput;

#[path = "cache_types/__type_5_runcacheinfo.rs"]
mod __type_5_runcacheinfo;
pub use self::__type_5_runcacheinfo::RunCacheInfo;

#[path = "cache_types/__type_6_cachepointer.rs"]
mod __type_6_cachepointer;
pub use self::__type_6_cachepointer::CachePointer;

#[path = "cache_types/__type_7_cacheoptions.rs"]
mod __type_7_cacheoptions;
pub use self::__type_7_cacheoptions::CacheOptions;

pub fn compute_fixture_hash(skill_path: &Path, eval_dir: &EvalDirName, eval_id: &str) -> io::Result<FixtureHash> {
    let fixtures_dir = skill_path.join(eval_dir.as_str()).join(eval_id).join("fixtures");
    if !fixtures_dir.is_dir() {
        return Ok(FixtureHash::empty());
    }

    let mut entries = Vec::new();
    collect_fixture_entries(&fixtures_dir, &fixtures_dir, &mut entries)?;
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut payload = String::new();
    for (relative_path, content_hash) in entries {
        payload.push_str(&relative_path);
        payload.push('\0');
        payload.push_str(&content_hash);
        payload.push('\n');
    }

    Ok(FixtureHash(sha256_digest(&payload)))
}

fn collect_fixture_entries(root: &Path, dir: &Path, entries: &mut Vec<(String, String)>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            collect_fixture_entries(root, &path, entries)?;
        } else if file_type.is_file() {
            let bytes = fs::read(&path)?;
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            entries.push((relative, sha256_digest_bytes(&bytes)));
        }
    }
    Ok(())
}

pub fn detect_runner_version(runner: Runner) -> Option<RunnerVersion> {
    let program = runner_program(runner);
    let output = std::process::Command::new(program).arg("--version").output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let version = text.lines().next()?.trim();
    if version.is_empty() {
        None
    } else {
        Some(RunnerVersion(version.to_string()))
    }
}

pub fn try_resolve_cache(
    out_dir: &Path,
    options: CacheOptions,
    key_input: &CacheKeyInput,
    reuse_input: &ReuseKeyInput,
) -> Option<CachePointer> {
    if !options.enabled {
        return None;
    }
    let key = CacheKey::from_input(key_input);
    if let Some(pointer) = lookup_exact(out_dir, &key, key_input) {
        return Some(pointer);
    }
    if options.reuse_completed {
        return lookup_reuse(out_dir, reuse_input);
    }
    None
}

pub fn runner_kind_label(runner: Runner) -> &'static str {
    runner_program(runner)
}

fn runner_program(runner: Runner) -> &'static str {
    match runner {
        Runner::Codex => "codex",
        Runner::ClaudeCode => "claude",
        Runner::CursorAgent => "cursor-agent",
        Runner::TrogonaiAgent => "trogonai-agent",
        Runner::OpenCode => "opencode",
        Runner::Pi => "pi",
    }
}

pub fn cache_root(out_dir: &Path) -> PathBuf {
    out_dir.join(".cache")
}

pub fn lookup_exact(out_dir: &Path, key: &CacheKey, current: &CacheKeyInput) -> Option<CachePointer> {
    read_pointer_if_fresh(&cache_root(out_dir).join(key.as_str()), current)
}

pub fn lookup_reuse(out_dir: &Path, current: &ReuseKeyInput) -> Option<CachePointer> {
    read_reuse_pointer_if_fresh(&current.slot(out_dir), current)
}

fn read_pointer_if_fresh(dir: &Path, current: &CacheKeyInput) -> Option<CachePointer> {
    let pointer = read_pointer(dir)?;
    if pointer.key_input == *current {
        Some(pointer)
    } else {
        let _ = fs::remove_dir_all(dir);
        None
    }
}

fn read_reuse_pointer_if_fresh(dir: &Path, current: &ReuseKeyInput) -> Option<CachePointer> {
    let pointer = read_pointer(dir)?;
    if ReuseKeyInput::of(&pointer.key_input) == *current {
        Some(pointer)
    } else {
        let _ = fs::remove_dir_all(dir);
        None
    }
}

fn read_pointer(dir: &Path) -> Option<CachePointer> {
    let path = dir.join(POINTER_FILE);
    let content = fs::read_to_string(path).ok()?;
    let pointer: CachePointer = serde_json::from_str(&content).ok()?;
    let report_dir = PathBuf::from(&pointer.report_dir);
    if !report_dir.join("report.json").is_file() {
        let _ = fs::remove_dir_all(dir);
        return None;
    }
    Some(pointer)
}

pub fn record_completion(
    out_dir: &Path,
    key: &CacheKey,
    key_input: &CacheKeyInput,
    report_dir: &Path,
    run_id: &str,
) -> io::Result<()> {
    let pointer = CachePointer {
        report_dir: report_dir.to_string_lossy().into_owned(),
        run_id: run_id.to_string(),
        key_input: key_input.clone(),
    };
    write_pointer(&cache_root(out_dir).join(key.as_str()), &pointer)?;
    write_pointer(&ReuseKeyInput::of(key_input).slot(out_dir), &pointer)
}

fn write_pointer(dir: &Path, pointer: &CachePointer) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let json = serde_json::to_string_pretty(pointer).expect("CachePointer serializes");
    fs::write(dir.join(POINTER_FILE), json)
}

pub fn apply_cache_hit(
    run: &mut RunRecord,
    key: &CacheKey,
    pointer: &CachePointer,
    report_dir: &Path,
) -> io::Result<RestoredArtifacts> {
    let source_report = PathBuf::from(&pointer.report_dir);
    let source_run = load_source_run(&source_report, &pointer.run_id)?;
    let restored = copy_run_artifacts(&source_report, &pointer.run_id, report_dir, &run.id)?;

    // Named field by field, not `..source_run`, so a field added to `RunRecord` later
    // fails this match rather than silently keeping `run`'s own (usually empty) value.
    // Everything bound to an underscore-prefixed name belongs to the run doing the
    // reusing, not the run being reused: its own id, case, scenario, iteration,
    // attempt, invocation count, paths, mirror path and cache slot must stay as `run`
    // already has them.
    let RunRecord {
        id: _id,
        eval_case_id: _eval_case_id,
        eval_slug: _eval_slug,
        split: _split,
        scenario_id: _scenario_id,
        iteration: _iteration,
        model_config_id: _model_config_id,
        runner_model,
        runner_model_source,
        skill_revision_id: _skill_revision_id,
        attempt: _attempt,
        status,
        runner_invocations: _runner_invocations,
        failure_kind,
        paths: _paths,
        mirror_path: _mirror_path,
        tool_grant: _tool_grant,
        artifacts,
        metrics,
        cache: _cache,
        skill_integrity,
        read_only_fixture_violations,
        warnings,
        mock_violations,
        case_score: _case_score,
        trace: _trace,
        grade_trace: _grade_trace,
    } = source_run;

    run.status = status;
    // Taken from the source and not left as the request's own: `--reuse-completed` forgets
    // the model on purpose, so the artifacts below can have been produced under a different
    // one, and reporting the model that was asked for would name a model that never ran.
    run.runner_model = runner_model;
    run.runner_model_source = runner_model_source;
    run.metrics = metrics;
    run.artifacts = artifacts
        .into_iter()
        .map(|artifact| rewrite_artifact_run_id(artifact, &pointer.run_id, &run.id))
        .collect();
    run.skill_integrity = skill_integrity;
    run.failure_kind = failure_kind;
    run.read_only_fixture_violations = read_only_fixture_violations;
    run.warnings = warnings;
    run.mock_violations = mock_violations;
    run.cache = Some(RunCacheInfo {
        hit: true,
        source_run_id: pointer.run_id.clone(),
        key: key.as_str().to_string(),
    });
    Ok(restored)
}

#[path = "cache_types/__type_8_restoredartifacts.rs"]
mod __type_8_restoredartifacts;
pub use self::__type_8_restoredartifacts::RestoredArtifacts;

fn load_source_run(source_report: &Path, run_id: &str) -> io::Result<RunRecord> {
    let content = fs::read_to_string(source_report.join("report.json"))?;
    let document: super::report::ReportDocument =
        serde_json::from_str(&content).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    document
        .runs
        .into_iter()
        .find(|run| run.id == run_id)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("run {run_id} not found")))
}

fn rewrite_artifact_run_id(
    mut artifact: serde_json::Value,
    source_run_id: &str,
    dest_run_id: &str,
) -> serde_json::Value {
    let from = format!("runs/{source_run_id}/");
    let to = format!("runs/{dest_run_id}/");
    if let Some(object) = artifact.as_object_mut() {
        for (_, value) in object.iter_mut() {
            if let Some(text) = value.as_str() {
                if text.starts_with(&from) {
                    *value = serde_json::Value::String(text.replacen(&from, &to, 1));
                }
            }
        }
    }
    artifact
}

fn copy_run_artifacts(
    source_report: &Path,
    source_run_id: &str,
    dest_report: &Path,
    dest_run_id: &str,
) -> io::Result<RestoredArtifacts> {
    let source_run_dir = source_report.join("runs").join(source_run_id);
    let dest_run_dir = dest_report.join("runs").join(dest_run_id);
    fs::create_dir_all(&dest_run_dir)?;

    let mut restored = RestoredArtifacts::default();
    for name in ["transcript.jsonl", "timing.json", MOCK_CALLS_LOG_NAME] {
        let source = source_run_dir.join(name);
        if source.is_file() {
            restored.add_file(fs::copy(&source, dest_run_dir.join(name))?);
        }
    }

    let source_workspace = source_run_dir.join("workspace");
    let dest_workspace = dest_run_dir.join("workspace");
    if source_workspace.is_dir() {
        copy_dir_recursive(&source_workspace, &dest_workspace, &mut restored)?;
    }
    Ok(restored)
}

fn copy_dir_recursive(src: &Path, dest: &Path, restored: &mut RestoredArtifacts) -> io::Result<()> {
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let target = dest.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&entry.path(), &target, restored)?;
        } else if file_type.is_file() {
            restored.add_file(fs::copy(entry.path(), &target)?);
        }
    }
    Ok(())
}

fn sanitize_dir_name(value: &str) -> String {
    let mut slug = String::new();
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            slug.push(ch);
        } else {
            slug.push('_');
        }
    }
    if slug.is_empty() {
        "eval".to_string()
    } else {
        slug
    }
}

fn sha256_digest(content: &str) -> String {
    sha256_digest_bytes(content.as_bytes())
}

fn sha256_digest_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("sha256:{}", super::hex_encode(hasher.finalize()))
}

fn sha256_hex(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    super::hex_encode(hasher.finalize())
}

#[cfg(test)]
#[path = "cache_tests.rs"]
mod tests;
