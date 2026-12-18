//! 表级结构元数据：由 `#[table_meta]` 生成，建表、索引同步和分区维护共用。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)] // 其余策略由实体宏在编译期生成，当前二进制未全部实例化。
pub enum PartitionStrategy {
    RangeDay,
    RangeMonth,
    RangeYear,
    Hash,
    List,
}

impl PartitionStrategy {
    pub fn is_range(self) -> bool {
        matches!(self, Self::RangeDay | Self::RangeMonth | Self::RangeYear)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartitionMeta {
    pub column: &'static str,
    pub strategy: PartitionStrategy,
    /// `None` 或 `Some(0)` 表示不删除超期分区。
    pub retention_days: Option<i32>,
    pub buckets: Option<u32>,
    pub values: &'static [&'static str],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexColumnMeta {
    pub name: &'static str,
    pub descending: bool,
    /// PostgreSQL 表达式索引的表达式；普通列为 `None`。
    pub expression: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexMeta {
    pub name: &'static str,
    pub columns: &'static [IndexColumnMeta],
    pub unique: bool,
    /// 部分索引的 WHERE 谓词；`None` 表示全量索引。
    pub predicate: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code, reason = "通用外键元数据支持全部 PostgreSQL 删除策略")]
pub enum ForeignKeyAction {
    NoAction,
    Restrict,
    Cascade,
    SetNull,
    SetDefault,
}

impl ForeignKeyAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoAction => "NO ACTION",
            Self::Restrict => "RESTRICT",
            Self::Cascade => "CASCADE",
            Self::SetNull => "SET NULL",
            Self::SetDefault => "SET DEFAULT",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForeignKeyMeta {
    pub name: &'static str,
    pub columns: &'static [&'static str],
    pub referenced_table: &'static str,
    pub referenced_columns: &'static [&'static str],
    pub on_delete: ForeignKeyAction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CheckMeta {
    pub name: &'static str,
    pub expression: &'static str,
}

pub trait TableMeta {
    const TABLE_COMMENT: &'static str;
    const COLUMN_META: &'static [crate::entities::ColumnMeta];
    const COLUMN_COMMENTS: &'static [(&str, &str)];
    const PARTITION: Option<PartitionMeta>;
    const INDEXES: &'static [IndexMeta];
    const FOREIGN_KEYS: &'static [ForeignKeyMeta];
    const CHECKS: &'static [CheckMeta];
}

#[cfg(test)]
#[allow(dead_code)]
mod fixtures {
    use axboot_entity_meta::table_meta;
    use sea_orm::entity::prelude::*;

    pub(super) mod day {
        use super::*;

        #[table_meta(
            table_comment = "按天分区测试表",
            scope = "platform",
            resource = "partition-day-fixture",
            partition_by = "created_at",
            partition_strategy = "range_day",
            partition_retention_days = 30,
            indexes = [
                index(name = "idx_fixture_created", columns = [("created_at", "desc")]),
                index(
                    name = "idx_fixture_unique",
                    columns = [("owner_id", "asc"), ("created_at", "desc")],
                    unique
                )
            ]
        )]
        #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
        #[sea_orm(table_name = "partition_day_fixture")]
        pub struct Model {
            #[column_meta(comment = "主键", primary_key)]
            pub id: i64,
            #[column_meta(comment = "归属 ID")]
            pub owner_id: i64,
            #[column_meta(comment = "创建时间")]
            pub created_at: DateTime,
        }

        #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
        pub enum Relation {}
        impl ActiveModelBehavior for ActiveModel {}
    }

    pub(super) mod month {
        use super::*;

        #[table_meta(
            table_comment = "按月分区测试表",
            scope = "platform",
            resource = "partition-month-fixture",
            partition_by = "created_at",
            partition_strategy = "range_month"
        )]
        #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
        #[sea_orm(table_name = "partition_month_fixture")]
        pub struct Model {
            #[column_meta(comment = "主键", primary_key)]
            pub id: i64,
            #[column_meta(comment = "创建时间")]
            pub created_at: DateTime,
        }

        #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
        pub enum Relation {}
        impl ActiveModelBehavior for ActiveModel {}
    }

    pub(super) mod year {
        use super::*;

        #[table_meta(
            table_comment = "按年分区测试表",
            scope = "platform",
            resource = "partition-year-fixture",
            partition_by = "created_at",
            partition_strategy = "range_year",
            partition_retention_days = 0
        )]
        #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
        #[sea_orm(table_name = "partition_year_fixture")]
        pub struct Model {
            #[column_meta(comment = "主键", primary_key)]
            pub id: i64,
            #[column_meta(comment = "创建时间")]
            pub created_at: DateTime,
        }

        #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
        pub enum Relation {}
        impl ActiveModelBehavior for ActiveModel {}
    }

    pub(super) mod hash {
        use super::*;

        #[table_meta(
            table_comment = "HASH 分区测试表",
            scope = "platform",
            resource = "partition-hash-fixture",
            partition_by = "owner_id",
            partition_strategy = "hash",
            partition_buckets = 8
        )]
        #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
        #[sea_orm(table_name = "partition_hash_fixture")]
        pub struct Model {
            #[column_meta(comment = "主键", primary_key)]
            pub id: i64,
            #[column_meta(comment = "归属 ID")]
            pub owner_id: i64,
        }

        #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
        pub enum Relation {}
        impl ActiveModelBehavior for ActiveModel {}
    }

    pub(super) mod list {
        use super::*;

        #[table_meta(
            table_comment = "LIST 分区测试表",
            scope = "platform",
            resource = "partition-list-fixture",
            partition_by = "status",
            partition_strategy = "list",
            partition_values = ["pending", "success"]
        )]
        #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
        #[sea_orm(table_name = "partition_list_fixture")]
        pub struct Model {
            #[column_meta(comment = "主键", primary_key)]
            pub id: i64,
            #[column_meta(comment = "状态")]
            pub status: String,
        }

        #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
        pub enum Relation {}
        impl ActiveModelBehavior for ActiveModel {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::table_meta::fixtures::{day, hash, list, month, year};
    use day::Model as DayModel;
    use hash::Model as HashModel;
    use list::Model as ListModel;
    use month::Model as MonthModel;
    use year::Model as YearModel;

    #[test]
    fn partition_metadata_is_generated_for_every_strategy() {
        let day = <DayModel as TableMeta>::PARTITION.unwrap();
        assert_eq!(day.column, "created_at");
        assert_eq!(day.strategy, PartitionStrategy::RangeDay);
        assert_eq!(day.retention_days, Some(30));

        let month = <MonthModel as TableMeta>::PARTITION.unwrap();
        assert_eq!(month.strategy, PartitionStrategy::RangeMonth);
        assert_eq!(month.retention_days, None);

        let year = <YearModel as TableMeta>::PARTITION.unwrap();
        assert_eq!(year.strategy, PartitionStrategy::RangeYear);
        assert_eq!(year.retention_days, Some(0));

        let hash = <HashModel as TableMeta>::PARTITION.unwrap();
        assert_eq!(hash.strategy, PartitionStrategy::Hash);
        assert_eq!(hash.buckets, Some(8));

        let list = <ListModel as TableMeta>::PARTITION.unwrap();
        assert_eq!(list.strategy, PartitionStrategy::List);
        assert_eq!(list.values, ["pending", "success"]);
    }

    #[test]
    fn index_metadata_preserves_names_uniqueness_and_order() {
        let indexes = <DayModel as TableMeta>::INDEXES;
        assert_eq!(indexes.len(), 2);
        assert_eq!(indexes[0].name, "idx_fixture_created");
        assert!(!indexes[0].unique);
        assert_eq!(indexes[0].columns[0].name, "created_at");
        assert!(indexes[0].columns[0].descending);

        assert_eq!(indexes[1].name, "idx_fixture_unique");
        assert!(indexes[1].unique);
        assert_eq!(indexes[1].columns[0].name, "owner_id");
        assert!(!indexes[1].columns[0].descending);
        assert_eq!(indexes[1].columns[1].name, "created_at");
        assert!(indexes[1].columns[1].descending);
    }
}
