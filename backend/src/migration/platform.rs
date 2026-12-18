//! 平台管理员、角色及授权种子。

use crate::platform::modules::base::authorization::models::{menu, role, role_menu, user_role};
use crate::platform::modules::base::identity::models::platform_user;
use anyhow::Result;
use sea_orm::{ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, Set};

pub(super) async fn seed_platform_admin(conn: &impl ConnectionTrait) -> Result<()> {
    if platform_user::Entity::find().one(conn).await?.is_some() {
        return Ok(());
    }
    let now = chrono::Utc::now().naive_utc();
    platform_user::ActiveModel {
        id: Set(crate::shared::idgen::next_id()),
        email: Set(Some("admin@example.com".to_string())),
        username: Set("admin".to_string()),
        phone: Set(None),
        miniapp_openid: Set(None),
        failed_attempts: Set(0),
        work_number: Set(None),
        locked_until: Set(None),
        // 初始管理员：admin / admin123（首次登录后请立即修改）
        password_hash: Set(crate::shared::password::hash_password("admin123")?),
        name: Set(Some("平台管理员".to_string())),
        avatar: Set(None),
        role: Set("super_admin".to_string()),
        org_id: Set(None),
        enabled: Set(true),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(conn)
    .await?;
    tracing::info!("seeded default platform admin");
    Ok(())
}

pub(super) async fn seed_platform_rbac(conn: &impl ConnectionTrait) -> Result<()> {
    let now = chrono::Utc::now().naive_utc();
    let admin_role = if let Some(existing) = role::Entity::find()
        .filter(role::Column::Code.eq("admin"))
        .one(conn)
        .await?
    {
        existing
    } else {
        role::ActiveModel {
            id: Set(crate::shared::idgen::next_id()),
            name: Set("平台管理员".to_string()),
            code: Set("admin".to_string()),
            description: Set("拥有平台全部菜单".to_string()),
            data_scope: Set("all".to_string()),
            enabled: Set(true),
            created_at: Set(now),
            updated_at: Set(now),
        }
        .insert(conn)
        .await?
    };

    if let Some(user) = platform_user::Entity::find()
        .filter(platform_user::Column::Email.eq("admin@example.com"))
        .one(conn)
        .await?
    {
        if user_role::Entity::find()
            .filter(user_role::Column::UserId.eq(user.id))
            .one(conn)
            .await?
            .is_none()
        {
            user_role::ActiveModel {
                user_id: Set(user.id),
                role_id: Set(admin_role.id),
            }
            .insert(conn)
            .await?;
        }
    }
    grant_admin_all_platform_menus(conn).await
}

pub(super) async fn grant_admin_all_platform_menus(conn: &impl ConnectionTrait) -> Result<()> {
    let Some(admin) = role::Entity::find()
        .filter(role::Column::Code.eq("admin"))
        .one(conn)
        .await?
    else {
        return Ok(());
    };
    let owned = role_menu::Entity::find()
        .filter(role_menu::Column::RoleId.eq(admin.id))
        .all(conn)
        .await?
        .into_iter()
        .map(|binding| binding.menu_id)
        .collect::<std::collections::HashSet<_>>();
    let menus = menu::Entity::find()
        .filter(menu::Column::Scope.eq("platform"))
        .all(conn)
        .await?;
    for item in menus {
        if owned.contains(&item.id) {
            continue;
        }
        role_menu::ActiveModel {
            role_id: Set(admin.id),
            menu_id: Set(item.id),
        }
        .insert(conn)
        .await?;
    }
    Ok(())
}
