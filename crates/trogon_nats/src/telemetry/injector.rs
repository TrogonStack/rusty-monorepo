use super::{name_matches, HeaderMap, HeaderName, Injector};

/// Adapts a mutable [`HeaderMap`] to the [`Injector`] a propagator writes to.
pub struct HeaderInjector<'a>(pub &'a mut HeaderMap);

impl Injector for HeaderInjector<'_> {
    fn set(&mut self, key: &str, value: String) {
        let mut retained = HeaderMap::new();
        for (name, values) in self.0.iter() {
            if !name_matches(name, key) {
                for value in values {
                    retained.append(name.clone(), value.as_str());
                }
            }
        }
        *self.0 = retained;
        let Some(name) = HeaderName::try_from(key).ok() else {
            return;
        };
        self.0.insert(name, value.as_str());
    }
}
