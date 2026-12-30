//! Identities proven with an NKey signature or a JWT.

use std::sync::Arc;

use async_nats::AuthError;

use super::{invalid_setting, ConnectError, ConnectOptions, ReadEnv};
use crate::constants::{ENV_NATS_CREDS, ENV_NATS_JWT, ENV_NATS_NKEY, ENV_NATS_SEED};
use crate::credential_value::{key_pair_from_seed, read_regular_file, CredentialValue, Location};

pub(super) async fn creds_file(opts: ConnectOptions, location: &Location) -> Result<ConnectOptions, ConnectError> {
    let path = location.path().map_err(invalid_setting(ENV_NATS_CREDS))?;
    read_regular_file(path)
        .await
        .and_then(|contents| opts.credentials(&contents))
        .map_err(ConnectError::InvalidCredentials)
}

pub(super) async fn nkey(opts: ConnectOptions, location: &Location) -> Result<ConnectOptions, ConnectError> {
    let seed = location.read_seed().await.map_err(invalid_setting(ENV_NATS_NKEY))?;
    Ok(opts.nkey(seed))
}

pub(super) async fn jwt(
    opts: ConnectOptions,
    jwt: &CredentialValue,
    seed: Option<&CredentialValue>,
    env: &impl ReadEnv,
) -> Result<ConnectOptions, ConnectError> {
    let jwt = jwt.resolve(env).await.map_err(invalid_setting(ENV_NATS_JWT))?;
    let Some(seed) = seed else {
        // async-nats drops a JWT that has no signing callback, which would connect
        // unauthenticated. The server ignores the signature of a bearer JWT and
        // rejects an empty one for any other.
        return Ok(opts.jwt(jwt, |_nonce| async { Ok(Vec::new()) }));
    };
    let invalid_seed = invalid_setting(ENV_NATS_SEED);
    let seed = seed.resolve(env).await.map_err(&invalid_seed)?;
    let key_pair = Arc::new(key_pair_from_seed(&seed).map_err(&invalid_seed)?);
    Ok(opts.jwt(jwt, move |nonce| {
        let key_pair = Arc::clone(&key_pair);
        async move { key_pair.sign(&nonce).map_err(AuthError::new) }
    }))
}
