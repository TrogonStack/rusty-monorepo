#[allow(clippy::wildcard_imports, reason = "the extracted type may refer to sibling items")]
#[allow(unused_imports, reason = "the extracted type may refer to sibling items")]
use super::*;

/// Every field of one item, ready to answer references against.
#[derive(Clone, Debug)]
pub struct OnePasswordItemFields {
    pub(super) item: OnePasswordItem,
    pub(super) fields: Vec<ItemField>,
}

impl OnePasswordItemFields {
    pub(super) fn parse(item: &OnePasswordItem, stdout: &str) -> Result<Self, SecretsError> {
        let malformed = |cause: String| SecretsError::MalformedItem {
            item: item.clone(),
            cause,
        };

        let value: serde_json::Value = serde_json::from_str(stdout)
            .map_err(|e| malformed(format!("op item get did not return valid JSON: {e}")))?;
        let raw = value
            .get("fields")
            .and_then(|f| f.as_array())
            .ok_or_else(|| malformed("op item get response has no `fields` array".to_string()))?;

        // Section fields arrive in this same flat array, distinguished only by
        // their `section` object, which is why they have to be read out here
        // rather than looked for somewhere else in the document.
        let mut fields = Vec::with_capacity(raw.len());
        for field in raw {
            if field.get("purpose").and_then(|p| p.as_str()) == Some("NOTES") {
                continue;
            }
            let Some(value) = field.get("value").and_then(|v| v.as_str()) else {
                continue;
            };
            let id = field.get("id").and_then(|i| i.as_str()).map(str::to_string);
            let label = field.get("label").and_then(|l| l.as_str()).map(str::to_string);
            // A field with neither is not addressable by anything a
            // reference could name.
            if id.is_none() && label.is_none() {
                continue;
            }
            let section = field.get("section");
            fields.push(ItemField {
                section_id: section
                    .and_then(|s| s.get("id"))
                    .and_then(|i| i.as_str())
                    .map(str::to_string),
                section_label: section
                    .and_then(|s| s.get("label"))
                    .and_then(|l| l.as_str())
                    .map(str::to_string),
                id,
                label,
                value: SecretString::from(value.to_string()),
            });
        }

        Ok(Self {
            item: item.clone(),
            fields,
        })
    }

    pub fn item(&self) -> &OnePasswordItem {
        &self.item
    }

    /// Picks the one field a reference to `name` should resolve to out of
    /// `candidates`, which are already filtered down to whatever the caller
    /// considered plausible (a section, or the lack of one): none is a miss,
    /// exactly one resolves, and two or more is an ambiguity error rather
    /// than a pick among them, since either one being wrong would silently
    /// hand back a secret from the wrong place.
    pub(super) fn resolve<'a>(
        &self,
        name: &str,
        candidates: &[&'a ItemField],
    ) -> Result<Option<&'a ItemField>, SecretsError> {
        match candidates {
            [] => Ok(None),
            [only] => Ok(Some(only)),
            many => Err(SecretsError::AmbiguousField {
                item: self.item.clone(),
                field: name.to_string(),
                candidates: many.iter().map(|field| field.address()).collect::<Vec<_>>().join(", "),
            }),
        }
    }

    /// The value `reference` addresses, if the item holds it: `Ok(None)` when
    /// nothing matches, `Err` when more than one field is plausibly what
    /// `reference` means.
    ///
    /// When `reference` names a section, candidates are the fields of that
    /// name in that section: `op://v/i/Prod/TOKEN` cannot be answered with
    /// the staging section's `TOKEN`, but two fields both named `TOKEN` in
    /// `Prod` itself, or one addressed by that section's id and another by a
    /// same-named section's label, are as ambiguous as any other case.
    ///
    /// When `reference` names no section, the precedence is:
    /// 1. A field of that name with no section at all, which is exact and
    ///    unambiguous, so it wins outright. Two such fields sharing a name is
    ///    still an ambiguity error rather than a pick between them.
    /// 2. Otherwise, the sectioned fields of that name, resolved the same
    ///    way: none is a miss, one resolves, more than one is an ambiguity
    ///    error. Real `op` was not checked against a live vault for this
    ///    exact case, so which one it would choose is unknown; guessing
    ///    risks silently handing back the wrong secret, and an error naming
    ///    the choices is the safer failure.
    pub fn get(&self, reference: &OnePasswordReference) -> Result<Option<&SecretString>, SecretsError> {
        let name = reference.field().as_str();
        let by_name: Vec<&ItemField> = self.fields.iter().filter(|field| field.matches_name(name)).collect();

        let matched = match reference.section() {
            Some(section) => {
                let in_section: Vec<&ItemField> = by_name
                    .into_iter()
                    .filter(|field| field.is_in_section(section))
                    .collect();
                self.resolve(name, &in_section)?
            }
            None => {
                let sectionless: Vec<&ItemField> =
                    by_name.iter().copied().filter(|field| field.has_no_section()).collect();
                if sectionless.is_empty() {
                    self.resolve(name, &by_name)?
                } else {
                    self.resolve(name, &sectionless)?
                }
            }
        };

        Ok(matched.map(|field| &field.value))
    }

    /// Every field this item offers, for an error to show when a reference
    /// resolves to nothing. Sorted and deduplicated so the hint reads the same
    /// way on every run.
    pub fn addresses(&self) -> Vec<String> {
        self.fields
            .iter()
            .map(ItemField::address)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Build from a flat map, for a stand-in backend in tests: a key holding
    /// a `/` is read back as `<section>/<label>`.
    #[cfg(test)]
    pub fn from_secret_map(item: &OnePasswordItem, map: &SecretMap) -> Self {
        let fields = map
            .sorted_keys()
            .into_iter()
            .filter_map(|key| {
                let value = map.get(key)?.clone();
                let (section_label, label) = match key.as_str().split_once('/') {
                    Some((section, label)) => (Some(section.to_string()), label.to_string()),
                    None => (None, key.as_str().to_string()),
                };
                Some(ItemField {
                    section_id: None,
                    section_label,
                    id: None,
                    label: Some(label),
                    value,
                })
            })
            .collect();
        Self {
            item: item.clone(),
            fields,
        }
    }
}
