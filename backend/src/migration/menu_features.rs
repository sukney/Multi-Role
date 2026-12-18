//! 平台页面按钮菜单种子。
//!
//! 结构是 `(页面菜单 code, scope, [(按钮名, 权限码, 排序)])`。
//! 新增业务页面时，在这里补一条即可让按钮权限出现在角色授权树里。

use super::menus::{ensure_button_menu, ensure_menu, ensure_menu_structure, find_seed_menu};
use crate::platform::modules::base::authorization::models::menu;
use anyhow::Result;
use sea_orm::{ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, Set};

type ButtonDefs = &'static [(&'static str, &'static str, i32)];

const BUTTON_MENUS: &[(&str, &str, ButtonDefs)] = &[
    (
        "platform_users",
        "platform",
        &[
            ("查看用户", "user:read", 10),
            ("管理用户", "user:manage", 11),
        ],
    ),
    (
        "platform_roles",
        "platform",
        &[
            ("查看角色", "role:read", 10),
            ("管理角色", "role:manage", 11),
        ],
    ),
    (
        "platform_menus",
        "platform",
        &[
            ("查看菜单", "menu:read", 10),
            ("管理菜单", "menu:manage", 11),
        ],
    ),
    (
        "platform_orgs",
        "platform",
        &[("查看部门", "org:read", 10), ("管理部门", "org:manage", 11)],
    ),
    (
        "platform_scheduled_tasks",
        "platform",
        &[
            ("查看任务", "scheduler:read", 10),
            ("管理任务", "scheduler:manage", 11),
        ],
    ),
    (
        "platform_cache_test",
        "platform",
        &[
            ("查看缓存", "cache:read", 10),
            ("管理缓存", "cache:manage", 11),
        ],
    ),
    (
        "platform_files",
        "platform",
        &[
            ("查看文件", "file:read", 10),
            ("上传文件", "file:upload", 11),
            ("删除文件", "file:delete", 12),
        ],
    ),
    (
        "platform_settings",
        "platform",
        &[("保存设置", "platform_settings:edit", 10)],
    ),
    (
        "platform_dictionaries",
        "platform",
        &[
            ("查看字典", "dictionary:read", 10),
            ("维护字典", "dictionary:manage", 11),
        ],
    ),
    (
        "platform_translations",
        "platform",
        &[
            ("查看翻译", "translation:read", 10),
            ("维护翻译", "translation:manage", 11),
        ],
    ),
    (
        "platform_login_logs",
        "platform",
        &[("查看日志", "audit:read", 10)],
    ),
    (
        "platform_operation_logs",
        "platform",
        &[("查看日志", "audit:read", 10)],
    ),
    (
        "platform_error_logs",
        "platform",
        &[("查看日志", "audit:read", 10)],
    ),
    (
        "platform_message_center",
        "platform",
        &[("查看消息", "message:inbox", 10)],
    ),
    (
        "platform_message_announcements",
        "platform",
        &[
            ("查看公告", "message:announcement", 10),
            ("发布公告", "message:announcement", 11),
            ("修改公告", "message:announcement", 12),
            ("撤回公告", "message:announcement", 13),
        ],
    ),
    (
        "platform_message_templates",
        "platform",
        &[
            ("查看模板", "message:template", 10),
            ("新建模板", "message:template", 11),
            ("修改模板", "message:template", 12),
            ("删除模板", "message:template", 13),
        ],
    ),
    (
        "platform_message_deliveries",
        "platform",
        &[
            ("查看记录", "message:delivery", 10),
            ("查看日志", "message:delivery", 11),
            ("重试投递", "message:delivery", 12),
        ],
    ),
];

async fn seed_button_menus(conn: &impl ConnectionTrait) -> Result<()> {
    let now = chrono::Utc::now().naive_utc();
    for (parent_code, scope, buttons) in BUTTON_MENUS {
        let Some(parent) = find_seed_menu(conn, scope, parent_code).await? else {
            continue;
        };
        for (name, permission, sort) in *buttons {
            ensure_button_menu(conn, parent.id, scope, name, permission, *sort, now).await?;
        }
    }
    Ok(())
}

/// 补齐平台菜单、按钮。
pub(super) async fn ensure_feature_menus(conn: &impl ConnectionTrait) -> Result<()> {
    ensure_menu_structure(conn).await?;
    seed_button_menus(conn).await?;
    grant_admin_platform_menus(conn).await?;
    Ok(())
}

/// 新增目录默认没有任何 role_menus，启动时把平台菜单补给 admin。
async fn grant_admin_platform_menus(conn: &impl ConnectionTrait) -> Result<()> {
    let menus = menu::Entity::find()
        .filter(menu::Column::Scope.eq("platform"))
        .all(conn)
        .await?;
    for item in menus {
        super::menus::grant_platform_menu(conn, item.id).await?;
    }
    Ok(())
}

/// 即使关闭启动种子，也保留缓存测试入口及其管理员授权。
pub(super) async fn ensure_cache_menu(conn: &impl ConnectionTrait) -> Result<()> {
    let Some(group) = find_seed_menu(conn, "platform", "platform_system_group").await? else {
        return Ok(());
    };
    let now = chrono::Utc::now().naive_utc();
    let page = ensure_menu(
        conn,
        super::menus::MenuSeed {
            scope: "platform",
            parent_code: Some("platform_system_group"),
            code: "platform_cache_test",
            name: "缓存测试",
            menu_type: "menu",
            path: "/cache-test",
            icon: "Coin",
            sort: 25,
            perm_code: "",
        },
        now,
    )
    .await?;
    let mut active: menu::ActiveModel = page.into();
    active.parent_id = Set(Some(group.id));
    let page = active.update(conn).await?;
    for (name, permission, sort) in [
        ("查看缓存", "cache:read", 10),
        ("管理缓存", "cache:manage", 11),
    ] {
        ensure_button_menu(conn, page.id, "platform", name, permission, sort, now).await?;
    }
    let buttons = menu::Entity::find()
        .filter(menu::Column::ParentId.eq(page.id))
        .all(conn)
        .await?;
    for menu_id in std::iter::once(group.id)
        .chain(std::iter::once(page.id))
        .chain(buttons.into_iter().map(|item| item.id))
    {
        super::menus::grant_platform_menu(conn, menu_id).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_parents_exist_in_menu_seeds() {
        let codes: std::collections::HashSet<_> = super::super::menus::PLATFORM_MENU_SEEDS
            .iter()
            .map(|def| def.code)
            .collect();
        for (parent, _, _) in BUTTON_MENUS {
            assert!(codes.contains(*parent), "按钮父菜单 {parent} 不存在");
        }
    }

    #[test]
    fn button_permissions_are_non_empty() {
        for (parent, _, buttons) in BUTTON_MENUS {
            assert!(!buttons.is_empty(), "菜单 {parent} 未配置按钮");
            for (_, permission, _) in *buttons {
                assert!(!permission.trim().is_empty(), "菜单 {parent} 存在空权限码");
            }
        }
    }
}