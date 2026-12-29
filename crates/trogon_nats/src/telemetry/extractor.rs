use super::{name_matches, Extractor, HeaderMap};

/// Adapts a [`HeaderMap`] to the [`Extractor`] a propagator reads from.
pub struct HeaderExtractor<'a>(pub &'a HeaderMap);

impl Extractor for HeaderExtractor<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        if let Some(value) = self.0.get(key) {
            return Some(value.as_str());
        }
        self.0
            .iter()
            .find(|(name, values)| name_matches(name, key) && !values.is_empty())
            .and_then(|(_, values)| values.first())
            .map(|value| value.as_str())
    }

    fn keys(&self) -> Vec<&str> {
        self.0.iter().map(|(name, _)| AsRef::<str>::as_ref(name)).collect()
    }

    fn get_all(&self, key: &str) -> Option<Vec<&str>> {
        let values: Vec<&str> = self
            .0
            .iter()
            .filter(|(name, _)| name_matches(name, key))
            .flat_map(|(_, values)| values.iter().map(|value| value.as_str()))
            .collect();
        (!values.is_empty()).then_some(values)
    }
}
