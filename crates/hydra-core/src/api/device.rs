//! Dev-OS fork: this PC as a device of the account, on our own server. The
//! server ties it to the session; the access token then says which one asks.

use super::*;

impl HydraApi {
    /// Whether the access token says which device it was given to.
    pub fn is_device(&self) -> bool {
        self.auth
            .lock()
            .ok()
            .and_then(|auth| {
                let part = auth.auth_token.split('.').nth(1)?;
                let bytes = crate::realtime::base64url_decode(part)?;
                let claims: Value = serde_json::from_slice(&bytes).ok()?;
                Some(claims.get("device")?.is_string())
            })
            .unwrap_or(false)
    }

    /// Names this PC for the account's other devices, and keeps the access
    /// token that says so.
    pub fn register_device(&self, name: &str, version: &str) -> Result<(), ApiError> {
        let generation = self.auth_generation();
        let refresh = self
            .auth
            .lock()
            .map(|a| a.refresh_token.clone())
            .unwrap_or_default();
        let answer = self.post(
            "/auth/device",
            &json!({ "refreshToken": refresh, "kind": "pc", "name": name, "version": version }),
            Options::public(),
        )?;
        let access = answer
            .get("accessToken")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let expires_in = answer
            .get("expiresIn")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        // signed out, or in as somebody else, while the server answered
        if access.is_empty() || !self.is_generation_current(generation) {
            return Ok(());
        }
        let expiration = now_ms() + (expires_in * 1000.0) as i64 - EXPIRATION_OFFSET_MS;
        if let Ok(mut auth) = self.auth.lock() {
            auth.auth_token = access.to_string();
            auth.expiration_timestamp = expiration;
        }
        let mut stored: Value = self.db.get(keys::AUTH).unwrap_or_else(|| json!({}));
        if let Some(stored) = stored.as_object_mut() {
            stored.insert("accessToken".into(), access.into());
            stored.insert("tokenExpirationTimestamp".into(), expiration.into());
        }
        let _ = self.db.put(keys::AUTH, &stored);
        Ok(())
    }
}
