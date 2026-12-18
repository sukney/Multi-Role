//! 实体运行时元数据注册表。
//!
//! 路径和 OpenAPI 模型只负责绑定实体，字段说明、短名称与审计字段统一读取
//! `#[table_meta]` / `#[column_meta]` 生成的数据。

use crate::entities::ColumnMeta;
use crate::shared::table_meta::PartitionMeta;

#[derive(Clone, Copy, Debug)]
pub struct EntityMetadata {
    pub columns: &'static [ColumnMeta],
    pub label: &'static str,
}

impl EntityMetadata {
    pub fn column(self, name: &str) -> Option<&'static ColumnMeta> {
        self.columns.iter().find(|column| column.name == name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityScope {
    Platform,
}

#[derive(Clone, Copy, Debug)]
pub struct EntityRegistration {
    pub scope: EntityScope,
    pub resource: &'static str,
    pub metadata: EntityMetadata,
}

#[derive(Clone, Copy, Debug)]
pub struct PartitionRegistration {
    pub table: &'static str,
    pub metadata: PartitionMeta,
}

#[derive(Clone, Copy, Debug)]
pub struct ModelRegistration {
    pub model: &'static str,
    pub scope: EntityScope,
    pub resource: &'static str,
}

inventory::collect!(EntityRegistration);
inventory::collect!(PartitionRegistration);
inventory::collect!(ModelRegistration);

fn find_registration(scope: EntityScope, resource: &str) -> Option<EntityMetadata> {
    inventory::iter::<EntityRegistration>()
        .find(|registration| registration.scope == scope && registration.resource == resource)
        .map(|registration| registration.metadata)
}

/// 根据 `/api/platform/{resource}/...` 通用解析实体元数据。
///
/// 资源名由实体上的 `#[table_meta(scope = "...", resource = "...")]` 注册，
/// 新增资源不需要修改此文件。
pub fn for_path(path: &str) -> Option<EntityMetadata> {
    let rest = path.strip_prefix("/api/platform/")?;
    let resource = rest.split('/').next().filter(|part| !part.is_empty())?;
    find_registration(EntityScope::Platform, resource)
}

/// 按文档所属端优先解析模型绑定；找不到时回退到任意同名的已注册模型。
///
/// 传入文档 scope 可在同名 DTO 场景下优先命中平台端实体元数据。
pub fn for_model_in_scope(
    model: &str,
    preferred_scope: Option<EntityScope>,
) -> Option<EntityMetadata> {
    let find = |scope: Option<EntityScope>| {
        inventory::iter::<ModelRegistration>()
            .find(|registration| {
                registration.model == model && scope.is_none_or(|scope| scope == registration.scope)
            })
            .and_then(|registration| find_registration(registration.scope, registration.resource))
    };

    find(preferred_scope).or_else(|| find(None))
}

#[cfg(test)]
#[allow(dead_code)]
mod registration_fixture {
    use axboot_entity_meta::table_meta;
    use sea_orm::entity::prelude::*;

    #[table_meta(
        table_comment = "测试资源表",
        label = "测试资源",
        scope = "platform",
        resource = "widgets"
    )]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "widgets")]
    pub struct Model {
        #[column_meta(comment = "测试名称", audit, primary_key)]
        pub name: String,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

#[cfg(test)]
#[allow(dead_code)]
mod model_registration_fixture {
    #[axboot_entity_meta::model_meta(scope = "platform", resource = "widgets")]
    pub struct WidgetResponse {
        pub name: String,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_and_model_share_entity_column_metadata() {
        let path = for_path("/api/platform/users/1").expect("platform user metadata");
        let model = for_model_in_scope("PlatformUserResponse", Some(EntityScope::Platform))
            .expect("user response metadata");
        assert_eq!(path.column("org_id").unwrap().label, Some("部门"));
        assert_eq!(
            path.column("org_id").unwrap().comment,
            model.column("org_id").unwrap().comment
        );

        let menu =
            for_model_in_scope("MenuView", Some(EntityScope::Platform)).expect("menu metadata");
        assert_eq!(menu.column("path").unwrap().comment, "前端路由路径");
    }

    #[test]
    fn table_meta_automatically_registers_new_resource_path() {
        let metadata =
            for_path("/api/platform/widgets/123").expect("annotation-registered widget metadata");
        assert_eq!(metadata.label, "测试资源");
        assert_eq!(metadata.column("name").unwrap().comment, "测试名称");
    }

    #[test]
    fn model_meta_automatically_registers_dto_binding() {
        let metadata = for_model_in_scope("WidgetResponse", Some(EntityScope::Platform))
            .expect("annotation-registered widget response metadata");
        assert_eq!(metadata.label, "测试资源");
        assert_eq!(metadata.column("name").unwrap().comment, "测试名称");
    }

    #[test]
    fn model_lookup_platform_scope_falls_back_to_registered_model() {
        let platform = for_model_in_scope("RoleView", Some(EntityScope::Platform))
            .expect("platform role metadata");
        let fallback = for_model_in_scope("RoleView", None).expect("fallback role metadata");

        assert_eq!(platform.columns.as_ptr(), fallback.columns.as_ptr());
    }

    #[test]
    fn unknown_path_or_model_has_no_entity_metadata() {
        assert!(for_path("/api/platform/unknown-resource").is_none());
        assert!(for_model_in_scope("PageQuery", None).is_none());
    }

    #[test]
    fn all_log_tables_register_partition_metadata_for_generic_maintenance() {
        let expected = [
            "platform_login_logs",
            "platform_operation_logs",
            "platform_error_logs",
            "scheduled_task_logs",
        ];
        for table in expected {
            let registration = inventory::iter::<PartitionRegistration>()
                .find(|registration| registration.table == table)
                .unwrap_or_else(|| panic!("{table} 未注册分区元数据"));
            assert_eq!(
                registration.metadata.strategy,
                crate::shared::table_meta::PartitionStrategy::RangeDay
            );
            assert_eq!(registration.metadata.retention_days, Some(30));
        }
    }
}
