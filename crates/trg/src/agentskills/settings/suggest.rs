fn normalize(text: &str) -> String {
    text.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut current = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let substitution = previous[j] + usize::from(ca != *cb);
            current.push(substitution.min(previous[j + 1] + 1).min(current[j] + 1));
        }
        previous = current;
    }
    previous[b.len()]
}

/// Up to three candidates that look like what was typed: containing it,
/// contained by it, or within two edits when nothing contains it. Anything
/// that matches more loosely than that is noise, so it yields none.
pub fn closest<'a>(wanted: &str, candidates: &[&'a str]) -> Vec<&'a str> {
    let wanted = normalize(wanted);
    if wanted.len() <= 2 {
        return Vec::new();
    }
    let mut matches: Vec<&'a str> = candidates
        .iter()
        .copied()
        .filter(|candidate| {
            let candidate = normalize(candidate);
            candidate.contains(&wanted) || wanted.contains(&candidate)
        })
        .collect();
    if matches.is_empty() && wanted.len() > 3 {
        matches = candidates
            .iter()
            .copied()
            .filter(|candidate| edit_distance(&wanted, &normalize(candidate)) <= 2)
            .collect();
    }
    if matches.len() > 3 {
        return Vec::new();
    }
    matches
}
