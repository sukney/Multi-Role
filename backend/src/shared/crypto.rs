//! 系统凭据（设置、对象存储）的加密、解密和安全脱敏。

use crate::shared::errors::{AppError, AppResult};
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use rand::rngs::OsRng;
use rand::RngCore;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

pub const CATEGORY: &str = "credentials";
const CIPHER_PREFIX: &str = "v1:";

fn is_secret(key: &str) -> bool {
    // 同时兼容 snake_case（access_key_id、webhook_url）与 camelCase（accessKeyId、webhookUrl）。
    let key = key
        .chars()
        .filter(|ch| !matches!(ch, '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect::<String>();
    matches!(
        key.as_str(),
        "webhook"
            | "webhookurl"
            | "accesskey"
            | "accesskeyid"
            | "accesskeysecret"
            | "secret"
            | "secretid"
            | "secretkey"
            | "token"
            | "password"
            | "appsecret"
            | "apikey"
            | "apisecret"
            | "clientsecret"
            | "privatekey"
            | "signingkey"
    ) || key.ends_with("secret")
        || key.ends_with("password")
        || key.ends_with("token")
}

fn parse_key(encoded: &str) -> AppResult<[u8; 32]> {
    let encoded = encoded.trim();
    if encoded.is_empty() {
        return Err(AppError::Validation(
            "凭据加密密钥未配置，请设置 credential_encryption_key".to_string(),
        ));
    }
    let bytes = if encoded.len() == 32 {
        encoded.as_bytes().to_vec()
    } else if encoded.len() == 64 && encoded.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        (0..32)
            .map(|index| {
                u8::from_str_radix(&encoded[index * 2..index * 2 + 2], 16)
                    .map_err(|_| AppError::Validation("凭据加密密钥格式无效".to_string()))
            })
            .collect::<AppResult<Vec<_>>>()?
    } else {
        STANDARD.decode(encoded).map_err(|_| {
            AppError::Validation(
                "凭据加密密钥必须为 32 字节原始密钥、64 位十六进制或 32 字节 Base64 编码"
                    .to_string(),
            )
        })?
    };
    bytes
        .try_into()
        .map_err(|_| AppError::Validation("凭据加密密钥必须为 32 字节".to_string()))
}

/// 在启动或发送前校验密钥，避免无效密钥导致逐条消息重复失败。
pub fn validate_key(encoded: &str) -> AppResult<()> {
    parse_key(encoded).map(|_| ())
}

pub fn encrypt(plaintext: &str, key: &str) -> AppResult<String> {
    let cipher = Aes256Gcm::new_from_slice(&parse_key(key)?)
        .map_err(|_| AppError::Validation("凭据加密密钥格式无效".to_string()))?;
    let mut nonce = [0_u8; 12];
    OsRng.fill_bytes(&mut nonce);
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: plaintext.as_bytes(),
                aad: CATEGORY.as_bytes(),
            },
        )
        .map_err(|_| AppError::internal("凭据加密失败"))?;
    Ok(format!(
        "{CIPHER_PREFIX}{}",
        STANDARD.encode([nonce.as_slice(), ciphertext.as_slice()].concat())
    ))
}

pub fn decrypt(ciphertext: &str, key: &str) -> AppResult<String> {
    let encoded = ciphertext
        .strip_prefix(CIPHER_PREFIX)
        .ok_or_else(|| AppError::internal("凭据密文版本无效"))?;
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| AppError::internal("凭据密文格式无效"))?;
    if bytes.len() <= 12 {
        return Err(AppError::internal("凭据密文长度无效"));
    }
    let cipher = Aes256Gcm::new_from_slice(&parse_key(key)?)
        .map_err(|_| AppError::Validation("凭据加密密钥格式无效".to_string()))?;
    let plaintext = cipher
        .decrypt(
            Nonce::from_slice(&bytes[..12]),
            Payload {
                msg: &bytes[12..],
                aad: CATEGORY.as_bytes(),
            },
        )
        .map_err(|_| AppError::internal("凭据解密失败，请检查加密密钥"))?;
    String::from_utf8(plaintext).map_err(|_| AppError::internal("凭据明文格式无效"))
}

/// 设置 API 的统一安全出口：任何密钥和 WebHook 只返回是否已配置。
pub fn mask(config: &Value) -> Value {
    mask_value(config)
}

fn mask_value(value: &Value) -> Value {
    match value {
        Value::Object(object) => {
            let mut result = Map::new();
            for (key, value) in object {
                if is_secret(key) {
                    let configured = value.as_str().is_some_and(|value| !value.is_empty());
                    result.insert(
                        key.clone(),
                        serde_json::json!({
                            "configured": configured,
                            "masked": if configured { "********" } else { "" }
                        }),
                    );
                } else {
                    result.insert(key.clone(), mask_value(value));
                }
            }
            Value::Object(result)
        }
        Value::Array(values) => Value::Array(values.iter().map(mask_value).collect()),
        _ => value.clone(),
    }
}

fn validate_credential_placeholders(value: &Value) -> AppResult<()> {
    match value {
        Value::Object(object) => {
            for (key, value) in object {
                if is_secret(key) {
                    if value.is_object() {
                        return Err(AppError::Validation(format!(
                            "密钥字段 {key} 必须提交新值或留空，不能提交脱敏占位对象"
                        )));
                    }
                    if value.as_str() == Some("********") {
                        return Err(AppError::Validation(format!(
                            "密钥字段 {key} 不能提交脱敏占位值"
                        )));
                    }
                    if value
                        .as_str()
                        .is_some_and(|value| value.starts_with(CIPHER_PREFIX))
                    {
                        return Err(AppError::Validation(format!("密钥字段 {key} 不能提交密文")));
                    }
                }
                validate_credential_placeholders(value)?;
            }
        }
        Value::Array(values) => {
            for value in values {
                validate_credential_placeholders(value)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// 判断配置树中是否包含需要加密/脱敏的凭据字段。
pub fn has_secret_fields(value: &Value) -> bool {
    match value {
        Value::Object(object) => object
            .iter()
            .any(|(key, value)| is_secret(key) || has_secret_fields(value)),
        Value::Array(values) => values.iter().any(has_secret_fields),
        _ => false,
    }
}

/// 将空密钥替换为当前层级的旧密文；没有旧值时删除空字段，以继承平台默认。
fn preserve_existing_credentials(input: &mut Value, existing: &Value) {
    let (Some(input), Some(existing)) = (input.as_object_mut(), existing.as_object()) else {
        return;
    };
    for (key, value) in input {
        if is_secret(key) {
            if value.as_str() == Some("") {
                if let Some(old) = existing.get(key).filter(|old| old.is_string()) {
                    *value = old.clone();
                } else {
                    *value = Value::Null;
                }
            }
        } else if let Some(old) = existing.get(key) {
            preserve_existing_credentials(value, old);
        }
    }
}

pub fn prepare_for_storage(input: &Value, existing: &Value, key: &str) -> AppResult<Value> {
    validate_credential_placeholders(input)?;
    let mut output = input.clone();
    preserve_existing_credentials(&mut output, existing);
    encrypt_credentials(&mut output, key)?;
    Ok(output)
}

fn encrypt_credentials(value: &mut Value, key: &str) -> AppResult<()> {
    match value {
        Value::Object(object) => {
            let mut remove = Vec::new();
            for (name, value) in object.iter_mut() {
                if is_secret(name) {
                    if value.is_null() || value.as_str() == Some("") {
                        remove.push(name.clone());
                    } else {
                        let plaintext = value.as_str().ok_or_else(|| {
                            AppError::Validation(format!("密钥字段 {name} 必须是字符串"))
                        })?;
                        if plaintext.starts_with(CIPHER_PREFIX) {
                            continue;
                        }
                        *value = Value::String(encrypt(plaintext, key)?);
                    }
                } else {
                    encrypt_credentials(value, key)?;
                }
            }
            for name in remove {
                object.remove(&name);
            }
        }
        Value::Array(values) => {
            for value in values {
                encrypt_credentials(value, key)?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub fn decrypt_config(mut config: Value, key: &str) -> AppResult<Value> {
    decrypt_credentials(&mut config, key)?;
    Ok(config)
}

fn decrypt_credentials(value: &mut Value, key: &str) -> AppResult<()> {
    match value {
        Value::Object(object) => {
            for (name, value) in object {
                if is_secret(name) {
                    if let Some(ciphertext) = value.as_str().filter(|value| !value.is_empty()) {
                        // 兼容早期按 camelCase 未识别而明文落库的凭据：无 v1: 前缀时原样保留，
                        // 下一次保存会由 encrypt_credentials 自动补加密。
                        if ciphertext.starts_with(CIPHER_PREFIX) {
                            *value = Value::String(decrypt(ciphertext, key)?);
                        }
                    }
                } else {
                    decrypt_credentials(value, key)?;
                }
            }
        }
        Value::Array(values) => {
            for value in values {
                decrypt_credentials(value, key)?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub fn version(config: &Value) -> String {
    let bytes = serde_json::to_vec(config).unwrap_or_default();
    hex(Sha256::digest(bytes).as_slice())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn encryption_key_accepts_raw_hex_and_base64_formats() {
        let raw = "0123456789abcdef0123456789abcdef";
        let base64 = STANDARD.encode(raw.as_bytes());
        for key in [raw, KEY, base64.as_str()] {
            validate_key(key).unwrap();
            let encrypted = encrypt("credential", key).unwrap();
            assert_eq!(decrypt(&encrypted, key).unwrap(), "credential");
        }
        assert!(validate_key("").is_err());
        assert!(validate_key("too-short").is_err());
        assert!(validate_key(&STANDARD.encode(b"too-short")).is_err());
    }

    #[test]
    fn encryption_round_trip_and_ciphertext_are_versioned() {
        let encrypted = encrypt("webhook-secret", KEY).unwrap();
        assert!(encrypted.starts_with(CIPHER_PREFIX));
        assert!(!encrypted.contains("webhook-secret"));
        assert_eq!(decrypt(&encrypted, KEY).unwrap(), "webhook-secret");
        assert!(decrypt(&encrypted, &"00".repeat(32)).is_err());
    }

    #[test]
    fn empty_credentials_inherit_existing_or_default() {
        let old_cipher = encrypt("old-hook", KEY).unwrap();
        let existing = json!({"wecom": {"webhook": old_cipher, "enabled": true}});
        let input = json!({"wecom": {"webhook": "", "enabled": false}});
        let prepared = prepare_for_storage(&input, &existing, KEY).unwrap();
        assert_eq!(prepared["wecom"]["webhook"], old_cipher);
        assert_eq!(prepared["wecom"]["enabled"], false);
        assert_eq!(
            decrypt_config(prepared.clone(), KEY).unwrap()["wecom"]["webhook"],
            "old-hook"
        );

        let prepared = prepare_for_storage(&input, &json!({}), KEY).unwrap();
        assert!(prepared["wecom"].get("webhook").is_none());
    }

    #[test]
    fn storage_encrypts_and_api_mask_hides_all_credentials() {
        let prepared = prepare_for_storage(
            &json!({"dingtalk": {"webhook": "https://example.invalid/hook", "secret": "sign"}}),
            &json!({}),
            KEY,
        )
        .unwrap();
        assert!(!prepared.to_string().contains("example.invalid"));
        let masked = mask(&prepared);
        let serialized = masked.to_string();
        assert!(!serialized.contains("v1:"));
        assert!(!serialized.contains("sign"));
        assert_eq!(serialized.matches("\"configured\":true").count(), 2);
        assert!(prepare_for_storage(&masked, &json!({}), KEY).is_err());
        let old_cipher = encrypt("old-hook", KEY).unwrap();
        assert!(
            prepare_for_storage(&json!({"wecom": {"webhook": old_cipher}}), &json!({}), KEY)
                .is_err()
        );
    }

    #[test]
    fn secret_field_detection_covers_nested_generic_settings() {
        assert!(has_secret_fields(
            &json!({ "integration": { "api_key": "value" } })
        ));
        assert!(has_secret_fields(&json!({ "refresh-token": "value" })));
        assert!(!has_secret_fields(
            &json!({ "enabled": true, "provider": "aliyun" })
        ));
    }

    #[test]
    fn decryption_only_touches_credentials() {
        let config = json!({"enabled": true, "wecom": {"webhook": encrypt("hook", KEY).unwrap()}});
        let plain = decrypt_config(config, KEY).unwrap();
        assert_eq!(plain["wecom"]["webhook"], "hook");
        assert_eq!(plain["enabled"], true);
    }

    #[test]
    fn secret_detection_covers_camel_case_provider_credentials() {
        for key in ["accessKeyId", "accessKeySecret", "secretId", "secretKey"] {
            assert!(is_secret(key), "{key}");
        }
        assert!(!is_secret("bucket"));
        let masked = mask(
            &json!({"oss": {"accessKeyId": "LTAI-visible", "accessKeySecret": "secret-visible"}}),
        );
        let serialized = masked.to_string();
        assert!(!serialized.contains("LTAI-visible"));
        assert!(!serialized.contains("secret-visible"));
        assert_eq!(serialized.matches("\"configured\":true").count(), 2);
    }

    #[test]
    fn legacy_plaintext_credentials_survive_decryption() {
        let config = json!({"providers": {"oss": {"accessKeyId": "LTAI-legacy"}}});
        let plain = decrypt_config(config, KEY).unwrap();
        assert_eq!(plain["providers"]["oss"]["accessKeyId"], "LTAI-legacy");
    }

    #[test]
    fn wechat_pay_credential_fields_are_encrypted_and_masked() {
        // site 端支付设置（payment 分类）提交的微信支付 V3 参数。
        let config = json!({
            "enabled": true,
            "provider": "wechat",
            "app_id": "wx1234567890",
            "mch_id": "1600000000",
            "api_v3_secret": "0123456789abcdef0123456789abcdef",
            "mch_cert_serial": "SERIAL123456",
            "private_key": "-----BEGIN PRIVATE KEY-----\nabc\n-----END PRIVATE KEY-----",
            "notify_url": "https://example.com/platform/public/pay/notify",
            "pay_scene": "JSAPI",
            "description": "交通费"
        });
        assert!(has_secret_fields(&config));

        let prepared = prepare_for_storage(&config, &json!({}), KEY).unwrap();
        // APIv3 密钥与商户私钥必须落库为密文。
        assert!(prepared["api_v3_secret"]
            .as_str()
            .unwrap()
            .starts_with(CIPHER_PREFIX));
        assert!(prepared["private_key"]
            .as_str()
            .unwrap()
            .starts_with(CIPHER_PREFIX));
        // 非敏感字段原样保存。
        assert_eq!(prepared["mch_id"], "1600000000");
        assert_eq!(prepared["app_id"], "wx1234567890");
        assert_eq!(prepared["mch_cert_serial"], "SERIAL123456");
        assert_eq!(
            prepared["notify_url"],
            "https://example.com/platform/public/pay/notify"
        );
        assert_eq!(prepared["pay_scene"], "JSAPI");

        // 出口脱敏：密钥只返回 configured/masked，非密钥字段明文返回。
        let masked = mask(&prepared);
        assert_eq!(masked["api_v3_secret"]["configured"], true);
        assert_eq!(masked["private_key"]["configured"], true);
        assert_eq!(masked["mch_id"], "1600000000");
        assert_eq!(masked["notify_url"], "https://example.com/platform/public/pay/notify");
        assert!(!masked.to_string().contains("BEGIN PRIVATE KEY"));

        // 脱敏对象不能被当作新值再次提交。
        assert!(prepare_for_storage(&masked, &json!({}), KEY).is_err());
    }
}
