//! NKey signing is not available yet, so connecting with one of these methods
//! fails rather than going out unauthenticated.

use super::{invalid_setting, ConnectError, ConnectOptions, NatsAuth, ReadEnv, SettingError};
use crate::constants::{ENV_NATS_CREDS, ENV_NATS_JWT, ENV_NATS_NKEY};

pub(super) async fn apply(
    _opts: ConnectOptions,
    auth: &NatsAuth,
    _env: &impl ReadEnv,
) -> Result<ConnectOptions, ConnectError> {
    let setting = match auth {
        NatsAuth::Credentials(_) => ENV_NATS_CREDS,
        NatsAuth::NKey(_) => ENV_NATS_NKEY,
        _ => ENV_NATS_JWT,
    };
    Err(invalid_setting(setting)(SettingError::SigningUnsupported))
}
