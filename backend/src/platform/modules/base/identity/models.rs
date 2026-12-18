use axboot_entity_meta::table_meta;
use sea_orm::entity::prelude::*;

pub mod platform_user {
    use super::*;

    #[table_meta(
        table_comment = "平台用户表",
        label = "用户",
        scope = "platform",
        resource = "users",
        indexes = [
            index(name = "platform_users_username_key", columns = [("username", "asc")], unique)
        ],
        keyword = ["name", "email", "username", "phone"],
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize)]
    #[sea_orm(table_name = "platform_users", schema_name = "public")]
    pub struct Model {
        #[column_meta(comment = "平台用户雪花 ID 主键", filter)]
        #[sea_orm(primary_key, auto_increment = false)]
        #[serde(with = "crate::shared::id_json")]
        pub id: i64,
        #[column_meta(
            comment = "邮箱地址（可选，仍可作登录凭证）",
            audit,
            max_length = 255,
            unique,
            format = "email",
            example = "admin@example.com",
            filter,
        )]
        pub email: Option<String>,
        #[column_meta(
            comment = "用户名（必填登录凭证 / 内部身份）",
            audit,
            max_length = 50,
            example = "admin",
            filter,
        )]
        pub username: String,

        /// 工号
        #[column_meta(comment = "工号", max_length = 30, example = "000001", filter)]
        pub work_number: Option<String>,

        #[column_meta(
            comment = "手机号（可选登录凭证）",
            audit,
            max_length = 20,
            example = "13800000000",
            filter,
        )]
        pub phone: Option<String>,
        #[column_meta(
            comment = "微信小程序 openid（订阅消息定向推送）",
            audit,
            max_length = 64,
            example = "o1x2x3x4x5x6x7x8x9x0"
        , filter)]
        pub miniapp_openid: Option<String>,
        #[column_meta(comment = "连续登录失败次数", default_value = "0", grid_hidden, grid_import = false)]
        pub failed_attempts: i32,
        #[column_meta(comment = "锁定到期时间（NULL 表示未锁定）", default_value = "now()", grid_hidden, grid_import = false)]
        pub locked_until: Option<DateTime>,
        #[column_meta(
            comment = "密码哈希（Argon2 PHC 字符串，约 97 字符）",
            label = "初始密码",
            max_length = 255,
            min_length = 6,
            grid_hidden
        )]
        pub password_hash: String,
        #[column_meta(comment = "用户姓名", audit, max_length = 50, example = "管理员", filter)]
        pub name: Option<String>,
        #[column_meta(comment = "头像 Data URL", grid_hidden, grid_import = false)]
        #[sea_orm(column_type = "Text")]
        pub avatar: Option<String>,
        #[column_meta(comment = "所属部门 ID", label = "部门", filter)]
        #[serde(with = "crate::shared::id_json::optional")]
        pub org_id: Option<i64>,
        #[column_meta(comment = "平台角色", max_length = 50, example = "admin", filter)]
        pub role: String,
        #[column_meta(comment = "是否启用", default_value = "true", filter)]
        pub enabled: bool,
        #[column_meta(comment = "创建时间", default_value = "now()", filter)]
        pub created_at: DateTime,
        #[column_meta(comment = "更新时间", default_value = "now()")]
        pub updated_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {
        #[sea_orm(
            belongs_to = "crate::platform::modules::base::organization::models::org::Entity",
            from = "Column::OrgId",
            to = "crate::platform::modules::base::organization::models::org::Column::Id"
        )]
        Org,
    }
    impl ActiveModelBehavior for ActiveModel {}
}
