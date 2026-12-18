//! 平台身份业务：登录、用户资料和角色分配的事务编排。

use super::models::platform_user::{ActiveModel, Column, Entity, Model};
use super::repository;
use crate::platform::modules::base::authorization::service as authorization;
use crate::platform::modules::base::organization;
use crate::shared::auth::{encode_platform_token, LoginRequest, LoginResponse, PlatformClaims};
use crate::shared::data_scope::DataAccess;
use crate::shared::db::AppState;
use crate::shared::errors::{validate_password_length, AppError, AppResult};
use crate::shared::query::{Page, PageQuery};
use crate::shared::response::{OperationAudit, ValidateRequest};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, DatabaseConnection, EntityTrait, QueryFilter,
    QueryOrder, Set, TransactionTrait,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[axboot_entity_meta::model_meta(scope = "platform", resource = "users")]
#[derive(Debug, Deserialize, ToSchema, axboot_api_macro::ValidateRequest)]
pub struct CreatePlatformUserRequest {
    /// 用户名
    #[schema(required = true, min_length = 1, max_length = 50, example = "alice")]
    pub username: String,
    /// 邮箱
    #[schema(format = "email", max_length = 255, example = "alice@example.com")]
    pub email: Option<String>,
    /// 手机号
    #[schema(max_length = 20, example = "13800000000")]
    pub phone: Option<String>,
    /// 微信小程序 openid（订阅消息定向推送）
    #[schema(max_length = 64, example = "o1x2x3x4x5x6x7x8x9x0")]
    pub miniapp_openid: Option<String>,
    /// 姓名
    #[schema(max_length = 50, example = "张三")]
    pub name: Option<String>,

    /// 工号
    #[schema(max_length = 30, example = "000001")]
    pub work_number: Option<String>,

    /// 密码
    #[schema(
        required = true,
        min_length = 6,
        max_length = 255,
        example = "secret123"
    )]
    pub password: String,
    #[serde(default, with = "crate::shared::id_json::optional")]
    #[schema(value_type = Option<String>)]
    pub org_id: Option<i64>,
    /// 角色
    #[serde(default, with = "crate::shared::id_json::sequence")]
    #[schema(value_type = Vec<String>, max_items = 1000)]
    pub role_ids: Vec<i64>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "users")]
#[derive(Debug, Deserialize, ToSchema, axboot_api_macro::ValidateRequest)]
pub struct UpdatePlatformUserRequest {
    /// 用户名
    #[schema(required = true, min_length = 1, max_length = 50, example = "alice")]
    pub username: String,
    /// 邮箱
    #[schema(format = "email", max_length = 255)]
    pub email: Option<String>,
    /// 手机号
    #[schema(max_length = 20, example = "13800000000")]
    pub phone: Option<String>,
    /// 微信小程序 openid（订阅消息定向推送）
    #[schema(max_length = 64, example = "o1x2x3x4x5x6x7x8x9x0")]
    pub miniapp_openid: Option<String>,
    /// 姓名
    #[schema(max_length = 50, example = "张三")]
    pub name: Option<String>,
    /// 工号
    #[schema(max_length = 30, example = "000001")]
    pub work_number: Option<String>,

    /// 密码
    #[schema(min_length = 6, max_length = 255)]
    pub password: Option<String>,
    #[serde(default, with = "crate::shared::id_json::optional")]
    #[schema(value_type = Option<String>)]
    pub org_id: Option<i64>,
    /// 角色
    #[serde(default, with = "crate::shared::id_json::sequence")]
    #[schema(value_type = Vec<String>, max_items = 1000)]
    pub role_ids: Vec<i64>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "users")]
#[derive(Debug, Deserialize, ToSchema, axboot_api_macro::ValidateRequest)]
pub struct UpdateOwnProfileRequest {
    /// 姓名
    #[schema(max_length = 50)]
    pub name: Option<String>,
    /// 邮箱
    #[schema(format = "email", max_length = 255)]
    pub email: Option<String>,
    /// 手机号
    #[schema(max_length = 20)]
    pub phone: Option<String>,
    /// 头像 Data URL
    pub avatar: Option<String>,
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "users")]
#[derive(Debug, Serialize, ToSchema)]
pub struct PlatformUserResponse {
    #[serde(with = "crate::shared::id_json")]
    #[schema(value_type = String)]
    pub id: i64,
    pub username: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    /// 微信小程序 openid（订阅消息定向推送）
    pub miniapp_openid: Option<String>,
    pub name: Option<String>,
    /// 工号
    pub work_number: Option<String>,
    #[serde(with = "crate::shared::id_json::optional")]
    #[schema(value_type = Option<String>)]
    pub org_id: Option<i64>,
    pub org_name: Option<String>,
    pub failed_attempts: i32,
    pub locked_until: Option<chrono::NaiveDateTime>,
    pub locked: bool,
    pub enabled: bool,
    #[serde(with = "crate::shared::id_json::sequence")]
    #[schema(value_type = Vec<String>)]
    pub role_ids: Vec<i64>,
    pub role_names: Vec<String>,
    pub created_at: chrono::NaiveDateTime,
}

impl PlatformUserResponse {
    pub fn build(
        model: Model,
        roles: Vec<authorization::RoleView>,
        org_name: Option<String>,
    ) -> Self {
        Self {
            id: model.id,
            username: model.username,
            email: model.email,
            phone: model.phone,
            miniapp_openid: model.miniapp_openid,
            name: model.name,
            work_number: model.work_number,
            org_id: model.org_id,
            org_name,
            locked: model
                .locked_until
                .is_some_and(|until| until > chrono::Utc::now().naive_utc()),
            failed_attempts: model.failed_attempts,
            locked_until: model.locked_until,
            enabled: model.enabled,
            role_ids: roles.iter().map(|role| role.id).collect(),
            role_names: roles.into_iter().map(|role| role.name).collect(),
            created_at: model.created_at,
        }
    }
}

pub async fn login(state: &AppState, payload: LoginRequest) -> AppResult<LoginResponse> {
    payload.validate_request()?;
    let db = &state.public_db;
    let account = payload.account.trim().to_string();
    let user = Entity::find()
        .filter(
            Condition::any()
                .add(Column::Email.eq(&account))
                .add(Column::Username.eq(&account))
                .add(Column::Phone.eq(&account)),
        )
        .one(db)
        .await?
        .ok_or(AppError::InvalidCredentials)?;
    if !user.enabled {
        return Err(AppError::Forbidden("账号已停用，请联系管理员".into()));
    }
    let now = chrono::Utc::now().naive_utc();
    if let Some(until) = user.locked_until {
        if until > now {
            let mins = ((until - now).num_seconds() + 59) / 60;
            return Err(AppError::AccountLocked(format!(
                "账号已锁定，请 {mins} 分钟后重试"
            )));
        }
    }
    if !crate::shared::password::verify_password(&user.password_hash, &payload.password)? {
        let attempts = user.failed_attempts + 1;
        let mut active: ActiveModel = user.into();
        active.updated_at = Set(now);
        if attempts >= state.config.auth.max_login_failed {
            active.failed_attempts = Set(0);
            active.locked_until = Set(Some(
                now + chrono::Duration::minutes(state.config.auth.lock_minutes),
            ));
            active.update(db).await?;
            return Err(AppError::AccountLocked(format!(
                "密码错误次数过多，账号已锁定 {} 分钟",
                state.config.auth.lock_minutes
            )));
        }
        active.failed_attempts = Set(attempts);
        active.locked_until = Set(None);
        active.update(db).await?;
        return Err(AppError::InvalidCredentials);
    }
    let claims = PlatformClaims::new(
        user.username.clone(),
        user.role.clone(),
        state.config.auth.jwt_expire_seconds,
    );
    let token = encode_platform_token(&claims, &state.config.auth)?;
    let mut active: ActiveModel = user.into();
    active.failed_attempts = Set(0);
    active.locked_until = Set(None);
    active.updated_at = Set(now);
    active.update(db).await?;
    Ok(LoginResponse {
        token,
        token_type: "Bearer",
        expires_in: state.config.auth.jwt_expire_seconds,
    })
}

pub async fn list_users(
    db: &DatabaseConnection,
    access: &DataAccess,
    q: &PageQuery,
) -> AppResult<Page<PlatformUserResponse>> {
    let query = Entity::find().filter(crate::data_access_user_condition!(
        access,
        Column::Id,
        Column::OrgId
    ));
    let query = crate::shared::query::apply_default_order(query, q, |query| {
        query.order_by_desc(Column::CreatedAt)
    });
    let (users, total) =
        crate::shared::query::paginate_select::<Entity, Column>(query, q, db).await?;
    let mut roles = repository::role_views_by_user(db, &users).await?;
    let orgs = repository::org_names(db, &users).await?;
    let items = users
        .into_iter()
        .map(|user| {
            let user_id = user.id;
            let org_name = user.org_id.and_then(|id| orgs.get(&id).cloned());
            PlatformUserResponse::build(user, roles.remove(&user_id).unwrap_or_default(), org_name)
        })
        .collect();
    Ok(Page::new(items, total))
}

pub async fn get_user(
    db: &DatabaseConnection,
    access: &DataAccess,
    id: i64,
) -> AppResult<PlatformUserResponse> {
    let model = repository::find_by_id(db, id).await?;
    organization::ensure_user_visible(access, &model)?;
    let roles = authorization::roles_for_user(db, id).await?;
    let org_name = if let Some(org_id) = model.org_id {
        repository::org_names(db, std::slice::from_ref(&model))
            .await?
            .remove(&org_id)
    } else {
        None
    };
    Ok(PlatformUserResponse::build(model, roles, org_name))
}

pub async fn create_user(
    db: &DatabaseConnection,
    actor: &Model,
    req: CreatePlatformUserRequest,
) -> AppResult<PlatformUserResponse> {
    req.validate_request()?;
    let txn = db.begin().await?;
    organization::repository::ensure_assignable_user_org(&txn, actor.org_id, req.org_id).await?;
    let username = req.username.trim().to_string();
    let email = req
        .email
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let phone = req
        .phone
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let miniapp_openid = req
        .miniapp_openid
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    repository::ensure_unique(&txn, &username, email.as_deref(), phone.as_deref(), None).await?;
    let now = chrono::Utc::now().naive_utc();
    let model = ActiveModel {
        id: Set(crate::shared::idgen::next_id()),
        email: Set(email),
        username: Set(username),
        phone: Set(phone),
        miniapp_openid: Set(miniapp_openid),
        work_number: Set(req.work_number),
        failed_attempts: Set(0),
        locked_until: Set(None),
        password_hash: Set(crate::shared::password::hash_password(&req.password)?),
        name: Set(req.name),
        avatar: Set(None),
        role: Set("user".into()),
        org_id: Set(req.org_id),
        enabled: Set(req.enabled.unwrap_or(true)),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(&txn)
    .await
    .map_err(|error| {
        AppError::write_conflict(error, "用户名、邮箱或手机号已存在", "用户所属部门不存在")
    })?;
    authorization::set_user_roles(&txn, model.id, req.role_ids).await?;
    let roles = authorization::roles_for_user(&txn, model.id).await?;
    let org_name = if let Some(id) = model.org_id {
        repository::org_names(&txn, std::slice::from_ref(&model))
            .await?
            .remove(&id)
    } else {
        None
    };
    txn.commit().await?;
    Ok(PlatformUserResponse::build(model, roles, org_name))
}

pub async fn update_user(
    db: &DatabaseConnection,
    actor: &Model,
    access: &DataAccess,
    id: i64,
    req: UpdatePlatformUserRequest,
) -> AppResult<(PlatformUserResponse, OperationAudit)> {
    req.validate_request()?;
    let txn = db.begin().await?;
    let existing = repository::find_by_id_for_update(&txn, id).await?;
    organization::ensure_user_visible(access, &existing)?;
    organization::ensure_user_org(&txn, access, req.org_id, existing.org_id).await?;
    if existing.username == actor.username && existing.enabled && req.enabled == Some(false) {
        return Err(AppError::Validation("不能停用当前登录用户".into()));
    }
    let username = req.username.trim().to_string();
    let email = req
        .email
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let phone = req
        .phone
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let miniapp_openid = req
        .miniapp_openid
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    repository::ensure_unique(
        &txn,
        &username,
        email.as_deref(),
        phone.as_deref(),
        Some(id),
    )
    .await?;
    let old_ids = authorization::list_user_role_ids(&txn, id).await?;
    let old_roles = authorization::roles_by_ids(&txn, &old_ids).await?;
    let old_names = old_roles
        .iter()
        .map(|role| role.name.clone())
        .collect::<Vec<_>>();
    let password_was_set = !existing.password_hash.is_empty();
    let password_changed = req.password.as_ref().is_some_and(|value| !value.is_empty());
    let mut active: ActiveModel = existing.clone().into();
    active.email = Set(email);
    active.username = Set(username);
    active.phone = Set(phone);
    active.miniapp_openid = Set(miniapp_openid);
    active.work_number = Set(req.work_number);
    active.name = Set(req.name);
    active.org_id = Set(req.org_id);
    active.enabled = Set(req.enabled.unwrap_or(existing.enabled));
    if let Some(password) = req.password.filter(|value| !value.is_empty()) {
        active.password_hash = Set(crate::shared::password::hash_password(&password)?);
    }
    active.updated_at = Set(chrono::Utc::now().naive_utc());
    let model = active.update(&txn).await.map_err(|error| {
        AppError::write_conflict(error, "用户名、邮箱或手机号已存在", "用户所属部门不存在")
    })?;
    authorization::set_user_roles(&txn, id, req.role_ids).await?;
    let roles = authorization::roles_for_user(&txn, id).await?;
    let new_names = roles
        .iter()
        .map(|role| role.name.clone())
        .collect::<Vec<_>>();
    let audit = OperationAudit::between(&existing, &model)
        .with_field(
            "role_ids",
            serde_json::json!(old_names),
            serde_json::json!(new_names),
        )
        .with_safe_field(
            "password",
            serde_json::json!(if password_was_set {
                "已设置"
            } else {
                "未设置"
            }),
            serde_json::json!(if password_changed {
                "已重置"
            } else if password_was_set {
                "已设置"
            } else {
                "未设置"
            }),
        );
    let org_name = if let Some(id) = model.org_id {
        repository::org_names(&txn, std::slice::from_ref(&model))
            .await?
            .remove(&id)
    } else {
        None
    };
    txn.commit().await?;
    Ok((PlatformUserResponse::build(model, roles, org_name), audit))
}

pub async fn delete_user(
    db: &DatabaseConnection,
    actor: &Model,
    access: &DataAccess,
    id: i64,
) -> AppResult<OperationAudit> {
    let txn = db.begin().await?;
    let target = repository::find_by_id_for_update(&txn, id).await?;
    organization::ensure_user_visible(access, &target)?;
    if target.username == actor.username {
        return Err(AppError::Validation("不能删除当前登录用户".into()));
    }
    repository::delete_user_roles(&txn, id).await?;
    Entity::delete_by_id(id).exec(&txn).await?;
    txn.commit().await?;
    Ok(OperationAudit::deleted(&target))
}

pub async fn set_user_roles(
    db: &DatabaseConnection,
    access: &DataAccess,
    id: i64,
    ids: Vec<i64>,
) -> AppResult<OperationAudit> {
    let txn = db.begin().await?;
    let target = repository::find_by_id_for_update(&txn, id).await?;
    organization::ensure_user_visible(access, &target)?;
    let old_ids = authorization::list_user_role_ids(&txn, id).await?;
    authorization::set_user_roles(&txn, id, ids.clone()).await?;
    txn.commit().await?;
    Ok(OperationAudit::default().with_field(
        "ids",
        serde_json::json!(crate::shared::id_json::to_json_strings(&old_ids)),
        serde_json::json!(crate::shared::id_json::to_json_strings(&ids)),
    ))
}

pub async fn unlock_user(
    db: &DatabaseConnection,
    access: &DataAccess,
    id: i64,
) -> AppResult<OperationAudit> {
    let existing = repository::find_by_id(db, id).await?;
    organization::ensure_user_visible(access, &existing)?;
    let mut active: ActiveModel = existing.clone().into();
    active.failed_attempts = Set(0);
    active.locked_until = Set(None);
    active.updated_at = Set(chrono::Utc::now().naive_utc());
    let model = active.update(db).await?;
    Ok(OperationAudit::between(&existing, &model))
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "users")]
#[derive(Debug, Deserialize, ToSchema, axboot_api_macro::ValidateRequest)]
pub struct ResetPasswordRequest {
    /// 密码
    #[schema(required = true, min_length = 6, max_length = 255)]
    pub password: String,
}

#[axboot_entity_meta::model_meta(scope = "platform", resource = "users")]
#[derive(Debug, Deserialize, ToSchema, axboot_api_macro::ValidateRequest)]
pub struct ChangeOwnPasswordRequest {
    /// 当前密码
    #[schema(required = true, max_length = 255)]
    pub old_password: String,
    /// 新密码
    #[schema(required = true, min_length = 6, max_length = 255)]
    pub new_password: String,
}

fn normalize_avatar(value: Option<String>) -> AppResult<Option<String>> {
    let Some(value) = value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    else {
        return Ok(None);
    };
    let supported = [
        "data:image/png;base64,",
        "data:image/jpeg;base64,",
        "data:image/webp;base64,",
    ]
    .iter()
    .any(|prefix| value.starts_with(prefix));
    if !supported || value.len() > 512 * 1024 {
        return Err(AppError::Validation(
            "头像格式不支持或大小超过 512KB".into(),
        ));
    }
    Ok(Some(value))
}

pub async fn update_own_profile(
    db: &DatabaseConnection,
    user_id: i64,
    req: UpdateOwnProfileRequest,
) -> AppResult<(authorization::MeView, OperationAudit)> {
    req.validate_request()?;
    let name = req
        .name
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let email = req
        .email
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let phone = req
        .phone
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let avatar = normalize_avatar(req.avatar)?;
    let txn = db.begin().await?;
    let existing = repository::find_by_id_for_update(&txn, user_id).await?;
    repository::ensure_unique(
        &txn,
        &existing.username,
        email.as_deref(),
        phone.as_deref(),
        Some(user_id),
    )
    .await?;
    let had_avatar = existing.avatar.is_some();
    let mut active: ActiveModel = existing.clone().into();
    active.name = Set(name);
    active.email = Set(email);
    active.phone = Set(phone);
    active.avatar = Set(avatar);
    active.updated_at = Set(chrono::Utc::now().naive_utc());
    let model = active
        .update(&txn)
        .await
        .map_err(|error| AppError::write_conflict(error, "邮箱或手机号已存在", "用户不存在"))?;
    let audit = OperationAudit::between(&existing, &model).with_safe_field(
        "avatar",
        serde_json::json!(had_avatar),
        serde_json::json!(model.avatar.is_some()),
    );
    txn.commit().await?;
    let roles = authorization::roles_for_user(db, user_id).await?;
    Ok((
        authorization::MeView {
            id: model.id,
            org_id: model.org_id,
            username: model.username,
            email: model.email,
            phone: model.phone,
            name: model.name,
            avatar: model.avatar,
            roles: roles.into_iter().map(|role| role.name).collect(),
            enabled: model.enabled,
        },
        audit,
    ))
}

fn validate_own_password_change(
    stored_password: &str,
    req: &ChangeOwnPasswordRequest,
) -> AppResult<String> {
    req.validate_request()?;
    if !crate::shared::password::verify_password(stored_password, &req.old_password)? {
        return Err(AppError::Validation("当前密码不正确".into()));
    }
    let new_password = req.new_password.clone();
    validate_password_length(new_password.trim(), false)?;
    if new_password == req.old_password {
        return Err(AppError::Validation("新密码不能与当前密码相同".into()));
    }
    Ok(new_password)
}

pub async fn change_own_password(
    db: &DatabaseConnection,
    user_id: i64,
    req: ChangeOwnPasswordRequest,
) -> AppResult<OperationAudit> {
    let txn = db.begin().await?;
    let existing = repository::find_by_id_for_update(&txn, user_id).await?;
    let password = validate_own_password_change(&existing.password_hash, &req)?;
    let mut active: ActiveModel = existing.into();
    active.password_hash = Set(crate::shared::password::hash_password(&password)?);
    active.updated_at = Set(chrono::Utc::now().naive_utc());
    active.update(&txn).await?;
    let audit = OperationAudit::default().with_safe_field(
        "password",
        serde_json::json!("已设置"),
        serde_json::json!("已修改"),
    );
    txn.commit().await?;
    Ok(audit)
}

pub async fn reset_password(
    db: &DatabaseConnection,
    access: &DataAccess,
    id: i64,
    req: ResetPasswordRequest,
) -> AppResult<OperationAudit> {
    req.validate_request()?;
    let existing = repository::find_by_id(db, id).await?;
    organization::ensure_user_visible(access, &existing)?;
    let password = crate::shared::password::hash_password(req.password.trim())?;
    let was_set = !existing.password_hash.is_empty();
    let mut active: ActiveModel = existing.into();
    active.password_hash = Set(password);
    active.updated_at = Set(chrono::Utc::now().naive_utc());
    active.update(db).await?;
    Ok(OperationAudit::default().with_safe_field(
        "password",
        serde_json::json!(if was_set { "已设置" } else { "未设置" }),
        serde_json::json!("已重置"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_password_change_checks_current_password_and_new_password() {
        let mut req = serde_json::from_value::<ChangeOwnPasswordRequest>(serde_json::json!({
            "old_password": "old-secret",
            "new_password": "new-secret"
        }))
        .unwrap();
        assert_eq!(
            validate_own_password_change("old-secret", &req).unwrap(),
            "new-secret"
        );
        assert!(validate_own_password_change("wrong", &req).is_err());
        assert!(validate_own_password_change("", &req).is_err());
        req.new_password = "old-secret".into();
        assert!(validate_own_password_change("old-secret", &req).is_err());
        req.new_password = "12345".into();
        assert!(validate_own_password_change("old-secret", &req).is_err());
    }

    #[test]
    fn own_profile_avatar_requires_supported_data_url() {
        assert_eq!(normalize_avatar(None).unwrap(), None);
        assert_eq!(normalize_avatar(Some(" ".into())).unwrap(), None);
        assert!(normalize_avatar(Some("data:image/png;base64,aGVsbG8=".into())).is_ok());
        assert!(normalize_avatar(Some("https://example.com/avatar.png".into())).is_err());
        assert!(normalize_avatar(Some(format!(
            "data:image/png;base64,{}",
            "a".repeat(512 * 1024)
        )))
        .is_err());
    }

    #[test]
    fn user_requests_enforce_database_length_limits() {
        let valid = serde_json::from_value::<CreatePlatformUserRequest>(serde_json::json!({
            "username": "alice",
            "email": "alice@example.com",
            "phone": "13800000000",
            "name": "张三",
            "password": "123456"
        }))
        .unwrap();
        assert!(valid.validate_request().is_ok());

        for request in [
            serde_json::from_value::<CreatePlatformUserRequest>(serde_json::json!({
                "username": "u".repeat(51),
                "password": "123456"
            }))
            .unwrap(),
            serde_json::from_value::<CreatePlatformUserRequest>(serde_json::json!({
                "username": "alice",
                "email": "a".repeat(256),
                "password": "123456"
            }))
            .unwrap(),
            serde_json::from_value::<CreatePlatformUserRequest>(serde_json::json!({
                "username": "alice",
                "phone": "1".repeat(21),
                "password": "123456"
            }))
            .unwrap(),
            serde_json::from_value::<CreatePlatformUserRequest>(serde_json::json!({
                "username": "alice",
                "name": "名".repeat(51),
                "password": "123456"
            }))
            .unwrap(),
        ] {
            assert!(request.validate_request().is_err());
        }
    }
}
