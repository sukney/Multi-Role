use axboot_entity_meta::table_meta;
use sea_orm::entity::prelude::*;

pub mod file {
    use super::*;

    #[table_meta(
        table_comment = "对象存储文件元数据",
        label = "文件",
        scope = "platform",
        resource = "files",
        indexes = [
            // 文件列表只查未删除记录：部分索引让列表走不回表的索引扫描，且不随软删除行膨胀。
            index(name = "files_alive_created_id", columns = [("created_at", "desc"), ("id", "desc")], predicate = "status <> 'deleted'"),
            index(name = "files_status_created_id", columns = [("status", "asc"), ("created_at", "desc"), ("id", "desc")])
        ],
        checks = [check(name = "files_status_check", expression = "status IN ('uploading','completed','failed','deleted')")]
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "files", schema_name = "public")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub uploader_id: i64,
        #[column_meta(max_length = 255)]
        pub name: String,
        #[column_meta(max_length = 1024)]
        pub object_key: String,
        #[column_meta(max_length = 20)]
        pub provider: String,
        #[column_meta(max_length = 255)]
        pub bucket: String,
        #[column_meta(max_length = 512)]
        pub endpoint: String,
        #[column_meta(max_length = 100)]
        pub region: String,
        pub path_style: bool,
        #[column_meta(max_length = 255)]
        pub mime: String,
        #[column_meta(comment = "文件大小（字节）", db_type = "BIGINT")]
        pub size: i64,
        #[column_meta(max_length = 64, default_value = "")]
        pub sha256: String,
        #[column_meta(max_length = 255, default_value = "")]
        pub etag: String,
        #[column_meta(max_length = 20, default_value = "uploading")]
        pub status: String,
        #[sea_orm(default_value = "now()")]
        pub created_at: DateTime,
        pub completed_at: Option<DateTime>,
        pub deleted_at: Option<DateTime>,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

pub mod file_upload_session {
    use super::*;

    #[table_meta(
        table_comment = "对象存储上传会话",
        label = "上传会话",
        scope = "platform",
        resource = "file-upload-sessions",
        indexes = [index(name = "file_upload_sessions_file_unique", columns = [("file_id", "asc")], unique)],
        checks = [check(name = "file_upload_sessions_mode_check", expression = "mode IN ('single','multipart')")]
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "file_upload_sessions", schema_name = "public")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub file_id: i64,
        pub uploader_id: i64,
        #[column_meta(max_length = 1024, default_value = "")]
        pub upload_id: String,
        #[column_meta(max_length = 20)]
        pub mode: String,
        #[column_meta(comment = "分片大小（字节）", db_type = "BIGINT")]
        pub part_size: i64,
        #[column_meta(comment = "总分片数", db_type = "INTEGER")]
        pub total_parts: i32,
        #[column_meta(default_value = "[]")]
        pub parts: Json,
        #[column_meta(max_length = 20, default_value = "active")]
        pub status: String,
        #[sea_orm(default_value = "now()")]
        pub created_at: DateTime,
        pub expires_at: DateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}
