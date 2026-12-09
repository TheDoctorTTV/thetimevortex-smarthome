//! One-time import of device ids and local keys from the Tuya IoT cloud
//! (iot.tuya.com). Only used when the user presses "Import"; everyday control
//! is local.

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Serialize)]
pub struct CloudDevice {
    pub id: String,
    pub name: String,
    pub key: String,
    pub category: String,
    pub product: String,
}

pub fn region_host(region: &str) -> Option<&'static str> {
    Some(match region {
        "us" => "https://openapi.tuyaus.com",
        "us-e" => "https://openapi-ueaz.tuyaus.com",
        "eu" => "https://openapi.tuyaeu.com",
        "eu-w" => "https://openapi-weaz.tuyaeu.com",
        "cn" => "https://openapi.tuyacn.com",
        "in" => "https://openapi.tuyain.com",
        _ => return None,
    })
}

struct Client {
    http: reqwest::Client,
    host: &'static str,
    id: String,
    secret: String,
    token: String,
}

impl Client {
    async fn get(&self, path: &str) -> Result<Value, String> {
        let t = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
            .to_string();
        let content_hash = hex::encode(Sha256::digest(b""));
        let string_to_sign = format!("GET\n{content_hash}\n\n{path}");
        let msg = format!("{}{}{}{}", self.id, self.token, t, string_to_sign);
        let sign = hex::encode_upper(crate::tuya::hmac256(self.secret.as_bytes(), msg.as_bytes()));

        let mut req = self
            .http
            .get(format!("{}{}", self.host, path))
            .header("client_id", &self.id)
            .header("sign", sign)
            .header("t", &t)
            .header("sign_method", "HMAC-SHA256");
        if !self.token.is_empty() {
            req = req.header("access_token", &self.token);
        }
        let resp = req.send().await.map_err(|e| format!("network error: {e}"))?;
        let body: Value = resp
            .json()
            .await
            .map_err(|e| format!("unexpected reply from Tuya: {e}"))?;
        if body.get("success").and_then(Value::as_bool) != Some(true) {
            let msg = body.get("msg").and_then(Value::as_str).unwrap_or("unknown error");
            let code = body.get("code").map(|c| c.to_string()).unwrap_or_default();
            return Err(format!("Tuya cloud: {msg} (code {code})"));
        }
        Ok(body.get("result").cloned().unwrap_or(Value::Null))
    }
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

/// Fetch every device on the Smart Life account linked to the cloud project.
/// `any_device_id` is one device's id, used to find the account's user id.
pub async fn fetch_devices(
    region: &str,
    access_id: &str,
    access_secret: &str,
    any_device_id: &str,
) -> Result<Vec<CloudDevice>, String> {
    let host = region_host(region).ok_or("unknown region")?;
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| e.to_string())?;
    let mut c = Client {
        http,
        host,
        id: access_id.trim().to_string(),
        secret: access_secret.trim().to_string(),
        token: String::new(),
    };

    let tok = c.get("/v1.0/token?grant_type=1").await?;
    c.token = s(&tok, "access_token");
    if c.token.is_empty() {
        return Err("Tuya cloud did not return an access token".into());
    }

    let dev = c.get(&format!("/v1.0/devices/{}", any_device_id.trim())).await?;
    let uid = s(&dev, "uid");
    if uid.is_empty() {
        return Err("couldn't find the account that owns that device id".into());
    }

    let list = c.get(&format!("/v1.0/users/{uid}/devices")).await?;
    let arr = list.as_array().cloned().unwrap_or_default();
    Ok(arr
        .iter()
        .map(|d| CloudDevice {
            id: s(d, "id"),
            name: s(d, "name"),
            key: s(d, "local_key"),
            category: s(d, "category"),
            product: s(d, "product_name"),
        })
        .filter(|d| !d.id.is_empty())
        .collect())
}
