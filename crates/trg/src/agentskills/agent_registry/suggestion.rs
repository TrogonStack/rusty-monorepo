fn key(id: &str) -> String {
    id.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        .collect()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let substitution = previous[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            row.push((previous[j] + 1).min(row[j - 1] + 1).min(substitution));
        }
        previous = row;
    }
    previous[b.len()]
}

pub fn closest_agents<'a>(name: &str, valid: &[&'a str]) -> Vec<&'a str> {
    let wanted = key(name);
    if wanted.len() <= 2 {
        return Vec::new();
    }
    let mut matches: Vec<&str> = valid
        .iter()
        .copied()
        .filter(|id| {
            let known = key(id);
            known.contains(&wanted) || (known.len() > 2 && wanted.contains(&known))
        })
        .collect();
    if matches.is_empty() && wanted.len() > 3 {
        matches = valid
            .iter()
            .copied()
            .filter(|id| edit_distance(&key(id), &wanted) <= 2)
            .collect();
    }
    if matches.len() <= 3 {
        matches
    } else {
        Vec::new()
    }
}

#[cfg(test)]
#[path = "suggestion_tests.rs"]
mod tests;
