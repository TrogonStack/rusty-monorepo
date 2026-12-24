#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Everything a harness said about one run's tokens, including what it said that no reader
/// could add up.
///
/// One value rather than four counts beside a list of complaints, so a caller cannot
/// publish the counts and leave the complaints behind: reading the tokens and learning
/// that a field was garbled are the same lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessTokenUsage {
    pub(super) input_tokens: Option<u64>,
    pub(super) output_tokens: Option<u64>,
    pub(super) cached_tokens: Option<CacheTokens>,
    pub(super) unreadable: Vec<UnreadableUsageField>,
}

impl HarnessTokenUsage {
    /// The tokens of a run that never reached the point of reporting any: a run the clock
    /// ended, or one the harness failed before its terminal event. Nobody garbled anything,
    /// so there is nothing to warn about either.
    pub fn unreported() -> Self {
        Self {
            input_tokens: None,
            output_tokens: None,
            cached_tokens: None,
            unreadable: Vec::new(),
        }
    }

    /// Read one harness's usage block under that harness's own field names.
    ///
    /// `block` is `None` when the harness's terminal event carried no usage block at all,
    /// which reports the same counts as a block that named none of these fields: in both
    /// cases the harness said nothing, and saying nothing is not a contradiction.
    ///
    /// A field present but not readable as a non-negative integer is recorded in
    /// `unreadable` and leaves its count absent. An explicit `null` counts as unreadable
    /// rather than absent: a harness that names a field and fills it with nothing knew the
    /// field existed, which is exactly what the operator chasing the missing count needs to
    /// know.
    pub fn read(block: Option<&Value>, harness: Runner, fields: UsageFieldNames) -> Self {
        let mut unreadable = Vec::new();
        let input_tokens = read_count(block, harness, fields.input, &mut unreadable);
        let output_tokens = read_count(block, harness, fields.output, &mut unreadable);
        let cache_read = read_count(block, harness, fields.cache_read, &mut unreadable);
        let cache_write = read_count(block, harness, fields.cache_write, &mut unreadable);
        let cached_tokens = match (cache_read, cache_write) {
            (None, None) => None,
            (read, write) => Some(CacheTokens::parse(read, write).expect("read or write is Some by the match arm")),
        };
        Self {
            input_tokens,
            output_tokens,
            cached_tokens,
            unreadable,
        }
    }

    pub fn input_tokens(&self) -> Option<u64> {
        self.input_tokens
    }

    pub fn output_tokens(&self) -> Option<u64> {
        self.output_tokens
    }

    pub fn cached_tokens(&self) -> Option<CacheTokens> {
        self.cached_tokens
    }

    /// The one rule for `total_tokens`, so three runners parsing three different harnesses
    /// cannot each answer "what did this run cost in tokens" a different way.
    ///
    /// Deliberately excludes any cached count. Harnesses do not agree on whether a cached
    /// token is billed on top of the input count or already counted inside it, so folding a
    /// cached figure in here would smuggle that disagreement back into a number a reader is
    /// told is harness-independent. It answers only "how much fresh input and output did
    /// this run report"; `cached_tokens` carries the rest.
    pub fn total_tokens(&self) -> Option<u64> {
        match (self.input_tokens, self.output_tokens) {
            (None, None) => None,
            (input, output) => Some(input.unwrap_or(0) + output.unwrap_or(0)),
        }
    }

    /// Every field the harness wrote in a shape that is not a token count. Empty for a
    /// harness that reported nothing, which is the whole point of keeping the two apart.
    pub fn unreadable(&self) -> &[UnreadableUsageField] {
        &self.unreadable
    }

    #[cfg(test)]
    pub fn reported(input_tokens: Option<u64>, output_tokens: Option<u64>, cached_tokens: Option<CacheTokens>) -> Self {
        Self {
            input_tokens,
            output_tokens,
            cached_tokens,
            unreadable: Vec::new(),
        }
    }
}
