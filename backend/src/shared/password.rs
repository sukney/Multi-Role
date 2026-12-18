//! 密码哈希：Argon2id。
//!
//! 数据库列名沿用 `password_hash`，存的是 Argon2 PHC 字符串（`$argon2id$...`）。
//! 兼容历史明文库：`verify_password` 遇到非 PHC 格式的值时按明文比较，
//! 便于老库平滑迁移（下次改密即写入哈希）。

use crate::shared::errors::{AppError, AppResult};
use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;

/// PHC 前缀；用来判断库里存的是哈希还是历史明文。
const PHC_PREFIX: &str = "$argon2";

/// 生成密码哈希（每次调用使用新的随机盐）。
pub fn hash_password(plain: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(plain.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|error| AppError::internal(format!("密码哈希失败: {error}")))
}

/// 校验明文与库中记录是否匹配。
///
/// - 空哈希（从未设置密码）一律不通过；
/// - `$argon2` 开头走 Argon2 校验；
/// - 其他按历史明文比较，便于旧数据平滑过渡。
pub fn verify_password(stored: &str, plain: &str) -> AppResult<bool> {
    if stored.trim().is_empty() {
        return Ok(false);
    }
    if !stored.starts_with(PHC_PREFIX) {
        return Ok(stored == plain);
    }
    let parsed = PasswordHash::new(stored)
        .map_err(|error| AppError::internal(format!("密码哈希格式非法: {error}")))?;
    Ok(Argon2::default()
        .verify_password(plain.as_bytes(), &parsed)
        .is_ok())
}

/// 是否已经是哈希（用于判断是否需要重新哈希）。
pub fn is_hashed(stored: &str) -> bool {
    stored.starts_with(PHC_PREFIX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashed_password_round_trips() {
        let hashed = hash_password("s3cret-pass").expect("哈希应成功");
        assert!(is_hashed(&hashed));
        assert!(verify_password(&hashed, "s3cret-pass").expect("校验应成功"));
        assert!(!verify_password(&hashed, "wrong-pass").expect("校验应成功"));
    }

    #[test]
    fn same_password_produces_different_hashes() {
        let a = hash_password("same").expect("哈希应成功");
        let b = hash_password("same").expect("哈希应成功");
        assert_ne!(a, b, "随机盐应让同一密码产生不同哈希");
    }

    #[test]
    fn legacy_plaintext_still_verifies() {
        assert!(verify_password("admin123", "admin123").expect("校验应成功"));
        assert!(!verify_password("admin123", "other").expect("校验应成功"));
    }

    /// 回归：`platform_users.password_hash` 的列宽必须容得下 Argon2 PHC 串。
    /// Argon2id 默认参数生成约 97 字符（$argon2id$v=19$m=19456,t=2,p=1$salt$hash），
    /// 早期列宽写成 50，导致种子管理员插入时报 value too long for varchar(50)。
    #[test]
    fn argon2_phc_fits_password_hash_column() {
        let hashed = hash_password("admin123").expect("哈希应成功");
        assert!(
            hashed.len() <= 255,
            "Argon2 PHC 长度 {} 超过 password_hash 列宽 255（见 identity::models 的 column_meta）",
            hashed.len()
        );
        assert!(hashed.len() > 50, "若哈希短于 50 字符，说明参数被改过，请重新评估列宽");
    }

    #[test]
    fn empty_hash_never_verifies() {
        assert!(!verify_password("", "").expect("校验应成功"));
        assert!(!verify_password("   ", "anything").expect("校验应成功"));
    }
}