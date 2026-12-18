//! 平台 RBAC 实体仅经 public_db 访问，角色与关联关系均为平台维度。

pub mod role {
    use axboot_entity_meta::table_meta;
    use sea_orm::entity::prelude::*;
    #[table_meta(
        table_comment = "平台角色表",
        label = "角色",
        scope = "platform",
        resource = "roles",
        indexes = [
            index(name = "roles_code_key", columns = [("code", "asc")], unique)
        ],
        keyword = ["name", "code"],
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize)]
    #[sea_orm(table_name = "roles")]
    pub struct Model {
        #[column_meta(comment = "角色雪花 ID 主键", primary_key, filter)]
        #[serde(with = "crate::shared::id_json")]
        pub id: i64,
        #[column_meta(comment = "角色名称", audit, max_length = 100, example = "系统管理员", filter)]
        pub name: String,
        #[column_meta(comment = "角色编码", audit, max_length = 100, example = "admin", filter)]
        pub code: String,
        #[column_meta(comment = "角色描述", audit, max_length = 255, filter)]
        pub description: String,
        #[column_meta(
            labels = super::LABELS_DATA_SCOPE,
            comment = "数据权限：all/org/org_and_children/custom/self",
            max_length = 30,
            default_value = "all",
            filter,
        )]
        pub data_scope: String,
        #[column_meta(comment = "是否启用", default_value = "true", filter)]
        pub enabled: bool,
        #[column_meta(comment = "创建时间", default_value = "now()", filter)]
        pub created_at: DateTime,
        #[column_meta(comment = "更新时间", default_value = "now()")]
        pub updated_at: DateTime,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

pub mod user_role {
    use axboot_entity_meta::table_meta;
    use sea_orm::entity::prelude::*;
    #[table_meta(table_comment = "平台用户角色关联表", schema_scope = "platform")]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "user_roles")]
    pub struct Model {
        #[column_meta(comment = "用户 ID", primary_key)]
        pub user_id: i64,
        #[column_meta(comment = "角色 ID", primary_key)]
        pub role_id: i64,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

pub mod role_menu {
    use axboot_entity_meta::table_meta;
    use sea_orm::entity::prelude::*;
    #[table_meta(table_comment = "平台角色菜单关联表", schema_scope = "platform")]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "role_menus")]
    pub struct Model {
        #[column_meta(comment = "角色 ID", primary_key)]
        pub role_id: i64,
        #[column_meta(comment = "菜单 ID", primary_key)]
        pub menu_id: i64,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

pub mod role_org {
    use axboot_entity_meta::table_meta;
    use sea_orm::entity::prelude::*;
    #[table_meta(table_comment = "平台角色部门关联表", schema_scope = "platform")]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "role_orgs")]
    pub struct Model {
        #[column_meta(comment = "角色 ID", primary_key)]
        pub role_id: i64,
        #[column_meta(comment = "部门 ID", primary_key)]
        pub org_id: i64,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

/// 公共菜单目录由平台维护，所有端统一读取 public.menus。
pub mod menu {
    use axboot_entity_meta::table_meta;
    use sea_orm::entity::prelude::*;
    #[table_meta(
        table_comment = "菜单目录表",
        label = "菜单",
        scope = "platform",
        resource = "menus",
        indexes = [
            index(name = "menus_code_key", columns = [("code", "asc")], unique)
        ],
        keyword = ["name", "code", "path"],
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize)]
    #[sea_orm(table_name = "menus")]
    pub struct Model {
        #[column_meta(comment = "菜单雪花 ID 主键", primary_key, filter)]
        #[serde(with = "crate::shared::id_json")]
        pub id: i64,
        #[column_meta(label = "上级菜单", comment = "父菜单 ID，为空表示顶级菜单")]
        #[serde(with = "crate::shared::id_json::optional")]
        pub parent_id: Option<i64>,
        #[column_meta(comment = "菜单名称", audit, max_length = 100, example = "用户管理", filter)]
        pub name: String,
        #[column_meta(
            comment = "菜单编码（唯一）",
            audit,
            max_length = 100,
            unique,
            example = "platform_users",
            filter,
        )]
        pub code: String,
        #[column_meta(
            labels = super::LABELS_MENU_SCOPE,
            comment = "菜单归属：platform 平台端",
            max_length = 20,
            default_value = "platform",
            filter,
        )]
        pub scope: String,
        #[column_meta(
            labels = super::LABELS_MENU_TYPE,
            comment = "菜单类型：dir 目录 / menu 页面 / button 按钮",
            max_length = 20,
            default_value = "menu"
        , filter)]
        pub menu_type: String,
        #[column_meta(
            comment = "按钮权限标识（仅 button 类型使用）",
            max_length = 100,
            default_value = ""
        , filter)]
        pub perm_code: String,
        #[column_meta(comment = "前端路由路径", audit, max_length = 200, example = "/users", filter)]
        pub path: String,
        #[column_meta(comment = "图标名称", max_length = 100, example = "User", filter)]
        pub icon: String,
        #[column_meta(comment = "排序值，越小越靠前", default_value = "0", filter)]
        pub sort: i32,
        #[column_meta(comment = "创建时间", default_value = "now()", filter)]
        pub created_at: DateTime,
        #[column_meta(comment = "更新时间", default_value = "now()")]
        pub updated_at: DateTime,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {
        #[sea_orm(belongs_to = "Entity", from = "Column::ParentId", to = "Column::Id")]
        Parent,
    }
    impl ActiveModelBehavior for ActiveModel {}
}

// ---------------------------------------------------------------------------
// 枚举中文标签：实体在 `#[column_meta(labels = ...)]` 上引用，公共层不含业务词。
// ---------------------------------------------------------------------------

/// 角色数据权限
pub const LABELS_DATA_SCOPE: &[(&str, &str)] = &[
    ("all", "全部数据"),
    ("org", "本部门"),
    ("org_and_children", "本部门及下级"),
    ("custom", "指定部门"),
    ("self", "仅本人"),
];

/// 菜单归属端
pub const LABELS_MENU_SCOPE: &[(&str, &str)] = &[("platform", "平台端"), ("site", "站点端")];

/// 菜单类型
pub const LABELS_MENU_TYPE: &[(&str, &str)] = &[
    ("dir", "目录"),
    ("menu", "页面"),
    ("button", "按钮"),
];
