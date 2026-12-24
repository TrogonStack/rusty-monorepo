//! 1Password backend, addressed through an already-authenticated `op` CLI.
//!
//! # Why we shell out to `op` instead of the Connect API or a service account
//!
//! Both of those need infrastructure or a token this backend would then have
//! to manage: a Connect server to run, or a service-account token to store
//! somewhere (which begs the question this backend exists to answer). `op`
//! sidesteps both — it's already signed in via the 1Password desktop app, the
//! same session a developer's shell already trusts, so shelling out reuses
//! that session with nothing new to authenticate or store. This mirrors why
//! [`super::keychain`] shells out to `/usr/bin/security` rather than pulling
//! in a keyring crate: the local, already-unlocked CLI is the whole point.
//!
//! # Addressing
//!
//! A config var addresses this backend with a 1Password secret reference,
//! [`OnePasswordReference`]: `op://<vault>/<item>/<field>`, or
//! `op://<vault>/<item>/<section>/<field>` for a field inside a section. That
//! is 1Password's own addressing, and it is what the app's `Copy Secret
//! Reference` button puts on the clipboard, so a declaration is pasted rather
//! than translated.
//!
//! `op item get <item> --vault <vault> --format json` already reveals
//! concealed field values in its JSON output with no `--reveal` flag needed
//! (that flag only affects the masked human-readable table format), so one
//! call yields every field of an item at once. Reads are grouped by item for
//! that reason: four references into one item cost one subprocess, the same
//! way four keys at one OpenBao path cost one round trip. Switching to
//! `op read <reference>` would spend a subprocess per value instead.
//!
//! There is no [`SecretPath`]-shaped view of an item. A `"<vault>/<item>"`
//! path plus a field name is a fourth vocabulary nobody writes, and it cannot
//! express a section without inventing a spelling for one, so every caller
//! that wants a value here goes through [`OnePasswordReference`] and
//! [`OnePasswordItemFields::get`] instead.
//!
//! # Field matching
//!
//! `op` itself is looser than a literal comparison of what a reference names
//! against what `op item get --format json` reports, and this backend matches
//! the same way so a reference that resolves through `op read` also resolves
//! here: a field is addressable by its `label` or by its `id` (an imported
//! field can carry only the latter), matching is case-insensitive, and a
//! reference naming no section still reaches a field that happens to live in
//! one, provided that is unambiguous. See [`OnePasswordItemFields::get`] for
//! the exact precedence and why an ambiguous case is an error rather than a
//! guess.
//!
//! # Why the account is required
//!
//! A vault name is only unique *within* an account, and `op` will happily sign
//! a developer into several at once. Left to itself it resolves a bare
//! `--vault Ops` against whichever account it considers the default, which
//! is machine-local state — not something the config says — so the same
//! `[secrets.backends.<name>]` on two machines can address two different
//! vaults, and a personal account shadowing a work vault name is a silent
//! misread rather than an error. [`OpAccount`] is therefore mandatory and
//! every invocation carries `--account`: which account a path resolves against
//! is part of the address, and addresses belong in the config.
//!
//! # Why `op whoami` is not the health probe
//!
//! `op whoami` answers only for a session `op signin` (or a service account)
//! established. Under the desktop-app integration this backend is built
//! around it reports `account is not signed in` while every real read
//! succeeds, which made `trg doctor` call a perfectly healthy backend broken.
//! [`OnePasswordBackend::current_account`] asks `op account get` instead: it
//! needs the same live session an `item get` needs, so it fails exactly when
//! reads would.
//!
//! # What this does not do
//!
//! `set`/`delete`/`list` are unsupported: the items this backend reads are
//! managed by hand, via the 1Password app or `op` CLI directly, not through
//! `trg secret put/delete/list`. This is a read path onto secrets that
//! already exist, not a place `trg` writes to.

mod constants;
use constants::{ATTRIBUTES, OP_NO_CACHE, OP_TIMEOUT};
use std::collections::BTreeSet;
use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use secrecy::SecretString;
use serde::Deserialize;
use tokio::process::Command;
use tracing::Instrument;

use super::telemetry::{CliSpan, TIMEOUT};
use super::{BackendKind, SecretMap, SecretPath, SecretsError};
use crate::telemetry::propagation;

/// The `op` subcommands this backend drives, as a closed set so the one that
/// lands on a span is always a fixed phrase and never an argument.
#[derive(Debug, Clone, Copy)]
enum OpCommand {
    ItemGet,
    Read,
    AccountList,
    AccountGet,
}

impl OpCommand {
    fn as_str(self) -> &'static str {
        match self {
            Self::ItemGet => "item get",
            Self::Read => "read",
            Self::AccountList => "account list",
            Self::AccountGet => "account get",
        }
    }

    fn words(self) -> &'static [&'static str] {
        match self {
            Self::ItemGet => &["item", "get"],
            Self::Read => &["read"],
            Self::AccountList => &["account", "list"],
            Self::AccountGet => &["account", "get"],
        }
    }
}

/// Why a `ref = "op://..."` declaration could not be read as an address.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OpReferenceError {
    /// The scheme is kept rather than stripped for brevity, because it is
    /// what makes a reference paste verbatim out of 1Password, and because it
    /// cross-checks that the var and the backend it names agree about which
    /// product is being addressed.
    #[error(
        "1Password secret reference `{0}` must start with `op://`, the form 1Password's `Copy Secret Reference` yields"
    )]
    Scheme(String),

    #[error("1Password secret reference `{0}` must be `op://<vault>/<item>/<field>` or `op://<vault>/<item>/<section>/<field>`")]
    Shape(String),

    #[error("1Password secret reference `{0}` must not contain an empty segment")]
    EmptySegment(String),

    /// Silently ignoring the query would hand back the field's plain value
    /// while the config says it asked for something else, which is a wrong
    /// answer rather than a missing feature. So only the parameters
    /// 1Password documents for `op read` are accepted, and anything else is
    /// refused by name.
    #[error(
        "1Password secret reference `{reference}` carries `?{query}`, which is not a query `op read` documents; \
         use one of `attribute=<{ATTRIBUTES}>` (or `attr=`), or `ssh-format=openssh`"
    )]
    Query { reference: String, query: String },

    /// The vault and the item/title are handed to `op` as argv (see
    /// [`OnePasswordBackend::get_item`]), so a leading `-` there reads as a
    /// flag rather than as the value to look up: `op item get "--help"
    /// --vault NoSuchVault` prints help text and exits success instead of
    /// complaining about the vault, which this backend would then try to
    /// parse as the item's JSON. The section and field are never passed to
    /// `op`; they are matched against the JSON `op item get` returns, so a
    /// section or field legitimately named `-foo` is untouched by this check.
    #[error("1Password secret reference `{reference}` must not start with `-` in its {part}")]
    Dash { reference: String, part: OpReferencePart },
}

#[path = "onepassword_types/__type_1_opreferencepart.rs"]
mod __type_1_opreferencepart;
pub use self::__type_1_opreferencepart::OpReferencePart;

#[path = "onepassword_types/__type_2_opsegment.rs"]
mod __type_2_opsegment;
pub use self::__type_2_opsegment::OpSegment;

#[path = "onepassword_types/__type_3_onepassworditem.rs"]
mod __type_3_onepassworditem;
pub use self::__type_3_onepassworditem::OnePasswordItem;

#[path = "onepassword_types/__type_4_opattributekey.rs"]
mod __type_4_opattributekey;
pub use self::__type_4_opattributekey::OpAttributeKey;

#[path = "onepassword_types/__type_5_opattribute.rs"]
mod __type_5_opattribute;
pub use self::__type_5_opattribute::OpAttribute;

#[path = "onepassword_types/__type_6_opquery.rs"]
mod __type_6_opquery;
pub use self::__type_6_opquery::OpQuery;

#[path = "onepassword_types/__type_7_onepasswordreference.rs"]
mod __type_7_onepasswordreference;
pub use self::__type_7_onepasswordreference::OnePasswordReference;

/// One field of an item, as `op item get --format json` reports it.
///
/// The section is kept alongside the label rather than folded into it because
/// two sections of one item may hold a field of the same name, and 1Password
/// treats those as different fields.
#[derive(Clone, Debug)]
struct ItemField {
    /// `op` reports a section as an id plus, usually, a label. A reference
    /// written by hand or copied from the app names the label, but a section
    /// created by an import can arrive with only an id, so both are kept and
    /// either may be matched.
    section_id: Option<String>,
    section_label: Option<String>,
    /// A field's own id and label, kept the same way as the section's: a
    /// field created by an import can carry only an id, with no label at
    /// all, and `op` still lets a reference address it by that id.
    id: Option<String>,
    label: Option<String>,
    value: SecretString,
}

impl ItemField {
    fn has_no_section(&self) -> bool {
        self.section_id.is_none() && self.section_label.is_none()
    }

    /// Whether `section` names the section this field is in, matched against
    /// both the section's id and its label, case-insensitively because `op`
    /// itself resolves a reference that way.
    fn is_in_section(&self, section: &OpSegment) -> bool {
        let want = section.as_str().to_lowercase();
        [self.section_label.as_deref(), self.section_id.as_deref()]
            .into_iter()
            .flatten()
            .any(|known| known.to_lowercase() == want)
    }

    /// Whether `name` addresses this field, matched against both its label
    /// and its id, case-insensitively for the same reason as
    /// [`Self::is_in_section`].
    fn matches_name(&self, name: &str) -> bool {
        let want = name.to_lowercase();
        [self.label.as_deref(), self.id.as_deref()]
            .into_iter()
            .flatten()
            .any(|known| known.to_lowercase() == want)
    }

    /// The label if there is one, otherwise the id: `parse` never keeps a
    /// field with neither.
    fn name(&self) -> &str {
        self.label.as_deref().or(self.id.as_deref()).unwrap_or_default()
    }

    /// How this field is addressed, for an error to list when a reference
    /// resolves to nothing or to more than one field.
    fn address(&self) -> String {
        match self.section_label.as_deref().or(self.section_id.as_deref()) {
            Some(section) => format!("{section}/{}", self.name()),
            None => self.name().to_string(),
        }
    }
}

#[path = "onepassword_types/__type_8_onepassworditemfields.rs"]
mod __type_8_onepassworditemfields;
pub use self::__type_8_onepassworditemfields::OnePasswordItemFields;

#[path = "onepassword_types/__type_9_accounterror.rs"]
mod __type_9_accounterror;
pub use self::__type_9_accounterror::AccountError;

#[path = "onepassword_types/__type_10_opaccount.rs"]
mod __type_10_opaccount;
pub use self::__type_10_opaccount::OpAccount;

#[path = "onepassword_types/__type_11_signedinaccount.rs"]
mod __type_11_signedinaccount;
pub use self::__type_11_signedinaccount::SignedInAccount;

#[path = "onepassword_types/__type_12_currentaccount.rs"]
mod __type_12_currentaccount;
pub use self::__type_12_currentaccount::CurrentAccount;

#[path = "onepassword_types/__type_13_onepasswordbackend.rs"]
mod __type_13_onepasswordbackend;
pub use self::__type_13_onepasswordbackend::OnePasswordBackend;

#[path = "onepassword_types/__type_14_opread.rs"]
mod __type_14_opread;
pub use self::__type_14_opread::OpRead;

/// The account `filter` addresses, if `op` knows it.
pub fn resolve<'a>(filter: &OpAccount, known: &'a [SignedInAccount]) -> Option<&'a SignedInAccount> {
    known.iter().find(|a| filter.addresses(a))
}

/// The item a [`super::Backend`]-shaped `"<vault>/<item>"` path names.
#[cfg(test)]
#[path = "onepassword_tests.rs"]
mod tests;
