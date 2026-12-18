//! 公共菜单目录及按钮权限种子。
//!
//! 这里只声明「框架自带」的系统管理菜单。新增业务模块时，把菜单项追加到
//! [`PLATFORM_MENU_SEEDS`]，按钮权限追加到 `menu_features::BUTTON_MENUS` 即可。

use crate::platform::modules::base::authorization::models::{menu, role_menu};
use anyhow::Result;
use sea_orm::{ActiveModelTrait, ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, Set};

#[derive(Clone, Copy)]
pub(super) struct MenuSeed {
    pub scope: &'static str,
    pub parent_code: Option<&'static str>,
    pub code: &'static str,
    pub name: &'static str,
    pub menu_type: &'static str,
    pub path: &'static str,
    pub icon: &'static str,
    pub sort: i32,
    pub perm_code: &'static str,
}

macro_rules! seed {
    ($scope:expr, $parent:expr, $code:expr, $name:expr, $kind:expr, $path:expr, $icon:expr, $sort:expr $(,)?) => {
        MenuSeed {
            scope: $scope,
            parent_code: $parent,
            code: $code,
            name: $name,
            menu_type: $kind,
            path: $path,
            icon: $icon,
            sort: $sort,
            perm_code: "",
        }
    };
}

/// 带权限码的菜单种子（用于管理端菜单行直接绑定权限码）。
macro_rules! seed_perm {
    ($scope:expr, $parent:expr, $code:expr, $name:expr, $kind:expr, $path:expr, $icon:expr, $sort:expr, $perm:expr $(,)?) => {
        MenuSeed {
            scope: $scope,
            parent_code: $parent,
            code: $code,
            name: $name,
            menu_type: $kind,
            path: $path,
            icon: $icon,
            sort: $sort,
            perm_code: $perm,
        }
    };
}

pub(super) const PLATFORM_MENU_SEEDS: &[MenuSeed] = &[
    seed!(
        "platform",
        None,
        "platform_dashboard",
        "仪表盘",
        "menu",
        "/dashboard",
        "Odometer",
        10,
    ),
    seed!(
        "platform",
        None,
        "platform_message_group",
        "消息管理",
        "dir",
        "",
        "Message",
        20,
    ),
    seed!(
        "platform",
        None,
        "platform_access_group",
        "用户与权限",
        "dir",
        "",
        "UserFilled",
        30,
    ),
    seed!(
        "platform",
        Some("platform_access_group"),
        "platform_users",
        "用户管理",
        "menu",
        "/users",
        "User",
        10,
    ),
    seed!(
        "platform",
        Some("platform_access_group"),
        "platform_roles",
        "角色管理",
        "menu",
        "/roles",
        "Avatar",
        20,
    ),
    seed_perm!(
        "platform",
        Some("platform_access_group"),
        "platform_orgs",
        "部门管理",
        "menu",
        "/orgs",
        "OfficeBuilding",
        30,
        "org:read",
    ),
    seed!(
        "platform",
        Some("platform_access_group"),
        "platform_menus",
        "菜单管理",
        "menu",
        "/menus",
        "Menu",
        40,
    ),
    seed!(
        "platform",
        None,
        "platform_system_group",
        "系统配置",
        "dir",
        "",
        "Setting",
        40,
    ),
    seed!(
        "platform",
        Some("platform_system_group"),
        "platform_scheduled_tasks",
        "定时任务",
        "menu",
        "/scheduled-tasks",
        "Timer",
        10,
    ),
    seed!(
        "platform",
        Some("platform_system_group"),
        "platform_files",
        "文件管理",
        "menu",
        "/files",
        "Document",
        15,
    ),
    seed!(
        "platform",
        Some("platform_system_group"),
        "platform_settings",
        "系统设置",
        "menu",
        "/settings",
        "Setting",
        20,
    ),
    seed!(
        "platform",
        Some("platform_system_group"),
        "platform_cache_test",
        "缓存测试",
        "menu",
        "/cache-test",
        "Coin",
        25,
    ),
    seed!(
        "platform",
        Some("platform_system_group"),
        "platform_dictionaries",
        "数据字典",
        "menu",
        "/dictionaries",
        "Collection",
        30,
    ),
    seed!(
        "platform",
        Some("platform_system_group"),
        "platform_translations",
        "翻译管理",
        "menu",
        "/translations",
        "Document",
        40,
    ),
    seed!(
        "platform",
        None,
        "platform_audit_group",
        "日志审计",
        "dir",
        "",
        "Document",
        50,
    ),
    seed!(
        "platform",
        Some("platform_audit_group"),
        "platform_login_logs",
        "登录日志",
        "menu",
        "/login-logs",
        "Unlock",
        10,
    ),
    seed!(
        "platform",
        Some("platform_audit_group"),
        "platform_operation_logs",
        "操作日志",
        "menu",
        "/operation-logs",
        "Operation",
        20,
    ),
    seed!(
        "platform",
        Some("platform_audit_group"),
        "platform_error_logs",
        "系统错误日志",
        "menu",
        "/error-logs",
        "WarningFilled",
        30,
    ),
    // 收件箱：登录即可访问，权限码 message:inbox 用于角色授权树展示与统一口径。
    seed_perm!(
        "platform",
        Some("platform_message_group"),
        "platform_message_center",
        "消息中心",
        "menu",
        "/messages",
        "Bell",
        5,
        "message:inbox",
    ),
    seed_perm!(
        "platform",
        Some("platform_message_group"),
        "platform_message_announcements",
        "发送消息",
        "menu",
        "/message-announcements",
        "Promotion",
        10,
        "message:announcement",
    ),
    seed_perm!(
        "platform",
        Some("platform_message_group"),
        "platform_message_templates",
        "消息模板",
        "menu",
        "/message-templates",
        "DocumentCopy",
        20,
        "message:template",
    ),
    seed_perm!(
        "platform",
        Some("platform_message_group"),
        "platform_message_deliveries",
        "发送记录",
        "menu",
        "/message-deliveries",
        "Van",
        30,
        "message:delivery",
    ),
];

/// 已下线的菜单：种子列表里删掉后，这里把库里残留的行（含按钮与角色授权）一并清掉。
///
/// 移除或改名菜单时，把 `(scope, code)` 记到这里，可保证老库也被清理干净。
const RETIRED_MENUS: &[(&str, &str)] = &[];

async fn retire_menu(conn: &impl ConnectionTrait, scope: &str, code: &str) -> Result<()> {
    use sea_orm::Statement;
    let Some(row) = find_seed_menu(conn, scope, code).await? else {
        return Ok(());
    };
    let id = row.id;
    for sql in [
        "DELETE FROM public.role_menus WHERE menu_id = $1",
        "DELETE FROM public.menus WHERE parent_id = $1",
        "DELETE FROM public.menus WHERE id = $1",
    ] {
        conn.execute_raw(Statement::from_sql_and_values(
            conn.get_database_backend(),
            sql.to_string(),
            vec![id.into()],
        ))
        .await?;
    }
    Ok(())
}

pub(super) async fn find_seed_menu(
    conn: &impl ConnectionTrait,
    scope: &str,
    code: &str,
) -> Result<Option<menu::Model>> {
    Ok(menu::Entity::find()
        .filter(menu::Column::Scope.eq(scope))
        .filter(menu::Column::Code.eq(code))
        .one(conn)
        .await?)
}

pub(crate) async fn insert_menu_seed(
    conn: &impl ConnectionTrait,
    def: &MenuSeed,
    parent_id: Option<i64>,
    now: chrono::NaiveDateTime,
) -> Result<menu::Model> {
    Ok(menu::ActiveModel {
        id: Set(crate::shared::idgen::next_id()),
        parent_id: Set(parent_id),
        name: Set(def.name.to_string()),
        code: Set(def.code.to_string()),
        scope: Set(def.scope.to_string()),
        menu_type: Set(def.menu_type.to_string()),
        perm_code: Set(def.perm_code.to_string()),
        path: Set(def.path.to_string()),
        icon: Set(def.icon.to_string()),
        sort: Set(def.sort),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(conn)
    .await?)
}

async fn ensure_menu_group(
    conn: &impl ConnectionTrait,
    def: &MenuSeed,
    now: chrono::NaiveDateTime,
) -> Result<menu::Model> {
    if let Some(existing) = find_seed_menu(conn, def.scope, def.code).await? {
        let mut active: menu::ActiveModel = existing.into();
        active.parent_id = Set(None);
        active.name = Set(def.name.to_string());
        active.menu_type = Set("dir".to_string());
        active.perm_code = Set(def.perm_code.to_string());
        active.path = Set(String::new());
        active.icon = Set(def.icon.to_string());
        active.sort = Set(def.sort);
        active.updated_at = Set(now);
        return Ok(active.update(conn).await?);
    }
    insert_menu_seed(conn, def, None, now).await
}

async fn ensure_menu_page(
    conn: &impl ConnectionTrait,
    def: &MenuSeed,
    parent_id: Option<i64>,
    now: chrono::NaiveDateTime,
) -> Result<()> {
    if let Some(existing) = find_seed_menu(conn, def.scope, def.code).await? {
        let mut active: menu::ActiveModel = existing.into();
        active.parent_id = Set(parent_id);
        active.menu_type = Set("menu".to_string());
        active.perm_code = Set(def.perm_code.to_string());
        active.sort = Set(def.sort);
        active.updated_at = Set(now);
        active.update(conn).await?;
    } else {
        insert_menu_seed(conn, def, parent_id, now).await?;
    }
    Ok(())
}

/// 幂等补齐菜单目录、层级和已有授权的目录绑定。
pub(super) async fn ensure_menu_structure(conn: &impl ConnectionTrait) -> Result<()> {
    let now = chrono::Utc::now().naive_utc();
    for (scope, code) in RETIRED_MENUS {
        retire_menu(conn, scope, code).await?;
    }
    let mut group_ids = std::collections::HashMap::new();
    for def in PLATFORM_MENU_SEEDS.iter() {
        if def.menu_type == "dir" {
            let group = ensure_menu_group(conn, def, now).await?;
            group_ids.insert((def.scope, def.code), group.id);
        }
    }
    for def in PLATFORM_MENU_SEEDS.iter() {
        if def.menu_type != "dir" {
            let parent_id = def.parent_code.map(|code| group_ids[&(def.scope, code)]);
            ensure_menu_page(conn, def, parent_id, now).await?;
        }
    }
    conn.execute_raw(sea_orm::Statement::from_string(
        conn.get_database_backend(),
        "INSERT INTO public.role_menus (role_id, menu_id) \
         SELECT DISTINCT rm.role_id, p.id FROM public.role_menus rm \
         JOIN public.menus c ON c.id = rm.menu_id \
         JOIN public.menus p ON p.id = c.parent_id \
         WHERE p.scope = 'platform' AND p.menu_type = 'dir' ON CONFLICT DO NOTHING"
            .to_string(),
    ))
    .await?;

    Ok(())
}

pub(super) async fn ensure_menu(
    conn: &impl ConnectionTrait,
    def: MenuSeed,
    now: chrono::NaiveDateTime,
) -> Result<menu::Model> {
    if let Some(existing) = find_seed_menu(conn, def.scope, def.code).await? {
        return Ok(existing);
    }
    insert_menu_seed(conn, &def, None, now).await
}

pub(super) async fn ensure_button_menu(
    conn: &impl ConnectionTrait,
    parent_id: i64,
    scope: &str,
    name: &str,
    perm: &str,
    sort: i32,
    now: chrono::NaiveDateTime,
) -> Result<()> {
    if menu::Entity::find()
        .filter(menu::Column::ParentId.eq(parent_id))
        .filter(menu::Column::PermCode.eq(perm))
        .one(conn)
        .await?
        .is_some()
    {
        return Ok(());
    }
    let parent_code = menu::Entity::find_by_id(parent_id)
        .one(conn)
        .await?
        .map(|parent| parent.code)
        .unwrap_or_default();
    menu::ActiveModel {
        id: Set(crate::shared::idgen::next_id()),
        parent_id: Set(Some(parent_id)),
        name: Set(name.to_string()),
        code: Set(format!("{}_btn_{}", parent_code, perm.replace(':', "_"))),
        scope: Set(scope.to_string()),
        menu_type: Set("button".to_string()),
        perm_code: Set(perm.to_string()),
        path: Set(String::new()),
        icon: Set(String::new()),
        sort: Set(sort),
        created_at: Set(now),
        updated_at: Set(now),
    }
    .insert(conn)
    .await?;
    Ok(())
}

pub(super) async fn grant_platform_menu(conn: &impl ConnectionTrait, menu_id: i64) -> Result<()> {
    use crate::platform::modules::base::authorization::models::role;
    let Some(admin) = role::Entity::find()
        .filter(role::Column::Code.eq("admin"))
        .one(conn)
        .await?
    else {
        return Ok(());
    };
    if role_menu::Entity::find()
        .filter(role_menu::Column::RoleId.eq(admin.id))
        .filter(role_menu::Column::MenuId.eq(menu_id))
        .one(conn)
        .await?
        .is_none()
    {
        role_menu::ActiveModel {
            role_id: Set(admin.id),
            menu_id: Set(menu_id),
        }
        .insert(conn)
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod seed_tests {
    use super::*;

    #[test]
    fn platform_menu_codes_are_unique() {
        let mut codes = std::collections::HashSet::new();
        for def in PLATFORM_MENU_SEEDS {
            assert!(codes.insert(def.code), "重复菜单 code: {}", def.code);
        }
    }

    #[test]
    fn platform_menu_parents_exist_and_paths_are_absolute() {
        let dirs: std::collections::HashSet<_> = PLATFORM_MENU_SEEDS
            .iter()
            .filter(|def| def.menu_type == "dir")
            .map(|def| def.code)
            .collect();
        for def in PLATFORM_MENU_SEEDS
            .iter()
            .filter(|def| def.menu_type != "dir")
        {
            if let Some(parent) = def.parent_code {
                assert!(
                    dirs.contains(parent),
                    "{} 的父目录 {} 不存在",
                    def.code,
                    parent
                );
            }
            assert!(
                def.path.starts_with('/'),
                "{} 的 path 必须是绝对路径",
                def.code
            );
        }
    }
}