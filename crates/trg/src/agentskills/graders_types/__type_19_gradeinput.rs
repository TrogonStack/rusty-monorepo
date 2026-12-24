#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

#[derive(Debug, Clone, Copy)]
pub struct GradeInput<'a> {
    pub final_text: &'a str,
    pub run_dir: &'a Path,
    pub workspace_dir: &'a Path,
    pub outputs_dir: &'a Path,
    pub raw_transcript: &'a str,
    pub transcript: Option<&'a NormalizedTranscript>,
    pub skill_dir: &'a Path,
    /// The paths this run created under `outputs/`, as already indexed for the
    /// report. Backs `GradeTarget::CreatedFiles` without a second directory walk.
    pub created_files: &'a [String],
}

impl<'a> GradeInput<'a> {
    /// Declared outputs win, then whatever the agent left in its working
    /// directory, then the run directory for files placed there out of band.
    /// An unfound path reports as the workspace candidate, since that is where
    /// the agent was asked to write.
    pub fn resolve(&self, path: impl AsRef<Path>) -> PathBuf {
        let path = path.as_ref();
        let workspace_candidate = self.workspace_dir.join(path);
        for candidate in [
            self.outputs_dir.join(path),
            workspace_candidate.clone(),
            self.run_dir.join(path),
        ] {
            if candidate.exists() {
                return candidate;
            }
        }
        workspace_candidate
    }

    /// What this run staged, as the run itself recorded it. A run whose transcript
    /// could not be read is treated as one that staged somewhere unrecorded, since
    /// that is the reading that cannot credit the agent with the harness's work.
    pub(super) fn staged_skill(&self) -> StagedSkill {
        self.transcript
            .map(|transcript| transcript.staged_skill.clone())
            .unwrap_or_default()
    }

    pub(crate) fn target_content(&self, target: &GradeTarget) -> TargetContent {
        match target {
            GradeTarget::FinalText => TargetContent::Text(self.final_text.to_string()),
            GradeTarget::Transcript => TargetContent::Text(self.raw_transcript.to_string()),
            GradeTarget::File(path) => TargetContent::from_path(&self.resolve(path)),
            GradeTarget::AnyOutput => {
                let mut parts = vec![self.final_text.to_string()];
                collect_text(self.outputs_dir, &mut parts);
                TargetContent::Text(parts.join("\n"))
            }
            GradeTarget::CreatedFiles => TargetContent::Text(self.created_files.join("\n")),
            GradeTarget::Files(pattern) => self.matching_outputs(pattern),
            GradeTarget::MockCalls => match self.mock_calls() {
                Ok(Some(calls)) => TargetContent::Text(calls.into_text()),
                Ok(None) => TargetContent::Missing(NO_MOCK_SERVER_REASON.to_string()),
                Err(e) => TargetContent::Missing(format!("cannot read '{}': {e}", self.mock_calls_log().display())),
            },
        }
    }

    /// Why this run cannot be asked about `target`, if it cannot.
    ///
    /// Asked ahead of reading the target rather than folded into `TargetContent`,
    /// because every reader of that type has to turn what it finds into a pass or a
    /// fail, and this is the case where neither is honest.
    pub(crate) fn unobservable(&self, target: &GradeTarget) -> Option<UnobservableTarget> {
        match target {
            // Only an absent log is unobservable. A log that is there but unreadable is a
            // broken artifact of a run that did host a mock server, and withdrawing the
            // check from the score would report that as a control the harness never
            // offered, so it is left to the grader to fail on like any other.
            GradeTarget::MockCalls => match self.mock_calls() {
                Ok(None) => Some(UnobservableTarget::new(NO_MOCK_SERVER_REASON)),
                Ok(Some(_)) | Err(_) => None,
            },
            _ => None,
        }
    }

    pub(super) fn mock_calls_log(&self) -> PathBuf {
        self.run_dir.join(MOCK_CALLS_LOG_NAME)
    }

    /// The mock call log this run left behind.
    ///
    /// A mock server writes the log once it has loaded its mocks, so no log at all means
    /// none ever came up: the case declares no mocks, or the harness cannot host one and
    /// trg declined to start the run, or the server died before it could answer anything.
    pub(super) fn mock_calls(&self) -> io::Result<Option<RenderedMockCalls>> {
        RenderedMockCalls::read(&self.mock_calls_log())
    }

    /// Reads the output files a glob names, in path order so the same run grades
    /// the same way twice, each labelled so a verdict about one file is
    /// attributable to it.
    ///
    /// Only `outputs/` is walked, which is the tree `any_output` covers. Searching
    /// the workspace too would make a narrowed target read more than the wide one,
    /// and would hand the judge the agent's scratch files and the skill the harness
    /// staged alongside the work being graded.
    pub(super) fn matching_outputs(&self, pattern: &GlobPattern) -> TargetContent {
        let regex = pattern.within_outputs().compile();
        let mut matched = Vec::new();
        collect_matching(self.outputs_dir, self.outputs_dir, &regex, &mut matched);
        if matched.is_empty() {
            return TargetContent::Missing(format!("no file under outputs/ matches '{pattern}'"));
        }
        matched.sort_by(|(left, _), (right, _)| left.cmp(right));
        let parts: Vec<String> = matched
            .into_iter()
            .map(|(relative, body)| format!("=== {relative} ===\n{body}"))
            .collect();
        TargetContent::Text(parts.join("\n\n"))
    }
}
