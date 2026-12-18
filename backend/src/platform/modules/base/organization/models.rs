pub mod org {
    use axboot_entity_meta::table_meta;
    use sea_orm::entity::prelude::*;
    #[table_meta(
        table_comment = "平台部门表",
        label = "部门",
        scope = "platform",
        resource = "orgs",
        indexes = [
            index(name = "orgs_code_key", columns = [("code", "asc")], unique)
        ],
        keyword = ["name", "code"],
    )]
    #[derive(
        Clone, Debug, PartialEq, Eq, DeriveEntityModel, serde::Serialize, serde::Deserialize,
    )]
    #[sea_orm(table_name = "orgs")]
    pub struct Model {
        #[column_meta(comment = "部门雪花 ID 主键", primary_key, filter)]
        #[serde(with = "crate::shared::id_json")]
        pub id: i64,
        #[column_meta(label = "上级部门", comment = "父部门 ID，为空表示顶级部门", filter)]
        #[serde(with = "crate::shared::id_json::optional")]
        pub parent_id: Option<i64>,
        #[column_meta(comment = "部门名称", audit, max_length = 100, example = "公司", filter)]
        pub name: String,
        #[column_meta(comment = "部门编码（唯一）", audit, max_length = 100, unique, filter)]
        pub code: String,

        #[column_meta(comment = "部门性质", max_length = 30, filter)]
        pub nature: Option<String>,

        #[column_meta(comment = "排序值，越小越靠前", default_value = "0", filter)]
        pub sort: i32,
        #[column_meta(comment = "备注", max_length = 255, default_value = "", filter)]
        pub remark: String,
        #[column_meta(comment = "是否启用", default_value = "true", filter)]
        pub enabled: bool,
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
