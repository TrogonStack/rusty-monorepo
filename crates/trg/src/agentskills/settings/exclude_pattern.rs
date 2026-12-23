/// A skill name or glob a user excludes from installs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExcludePattern(String);

impl ExcludePattern {
    pub fn parse(text: &str) -> Option<Self> {
        let trimmed = text.trim();
        (!trimmed.is_empty()).then(|| Self(trimmed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Splits a comma separated list without breaking commas that belong to a
    /// brace group, an extglob, a character class or are escaped.
    pub fn split(value: &str) -> Vec<String> {
        let chars: Vec<char> = value.chars().collect();
        let mut braces: Vec<usize> = Vec::new();
        let mut extglobs: Vec<usize> = Vec::new();
        let mut commas: Vec<usize> = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c == '\\' {
                i += 1;
            } else if c == '[' {
                if let Some(end) = character_class_end(&chars, i) {
                    i = end;
                }
            } else if c == ',' {
                commas.push(i);
            } else if c == '{' {
                braces.push(i);
            } else if "?*+@!".contains(c) && chars.get(i + 1) == Some(&'(') {
                extglobs.push(i);
                i += 1;
            } else if c == '}' || c == ')' {
                let opener = if c == '}' { braces.pop() } else { extglobs.pop() };
                if let Some(start) = opener {
                    while commas.last().is_some_and(|comma| *comma > start) {
                        commas.pop();
                    }
                }
            }
            i += 1;
        }
        commas.push(chars.len());
        let mut start = 0;
        let mut patterns = Vec::new();
        for end in commas {
            let piece: String = chars[start.min(end)..end].iter().collect();
            start = end + 1;
            let piece = piece.trim();
            if !piece.is_empty() {
                patterns.push(piece.to_string());
            }
        }
        patterns
    }
}

fn character_class_end(chars: &[char], start: usize) -> Option<usize> {
    let negated = matches!(chars.get(start + 1), Some('!' | '^'));
    let first_member = start + if negated { 2 } else { 1 };
    let mut i = first_member;
    while i < chars.len() {
        if chars[i] == '\\' {
            i += 1;
        } else if chars[i] == '[' && chars.get(i + 1) == Some(&':') {
            if let Some(close) =
                (i + 2..chars.len().saturating_sub(1)).find(|&k| chars[k] == ':' && chars[k + 1] == ']')
            {
                let name = &chars[i + 2..close];
                if !name.is_empty() && name.iter().all(char::is_ascii_alphabetic) {
                    i = close + 1;
                }
            }
        } else if chars[i] == ']' && i > first_member {
            return Some(i);
        }
        i += 1;
    }
    None
}
