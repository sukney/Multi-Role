//! 把 `#[table_meta]` 的运行时元数据合成「表格投影」。

use crate::shared::grid::{CellKind, GridColumn, GridEntity, GridSpec};
use crate::shared::table_meta::TableMeta;
use sea_orm::{Iterable, RelationTrait};

/// 导入 / 导出都不处理的内部列（主键、乐观锁版本、时间戳、自动外部 ID）。
const INTERNAL_COLUMNS: &[&str] = &["version", "created_at", "updated_at", "external_id"];

pub fn build<E>() -> GridSpec
where
    E: GridEntity,
    E::Model: TableMeta,
    E::Relation: RelationTrait + Iterable,
{
    let table = <E as GridEntity>::table_name();
    let label = table_label(<E::Model as TableMeta>::TABLE_COMMENT);

    // 归属列：实体自己声明（`#[column_meta(scope)]`），公共层不写死列名
    let scope_column = <E::Model as TableMeta>::COLUMN_META
        .iter()
        .find(|meta| meta.scope)
        .map(|meta| meta.name);
    let has_external_id = <E::Model as TableMeta>::COLUMN_META
        .iter()
        .any(|meta| meta.name == "external_id");

    let unique_sets: Vec<Vec<&'static str>> = <E::Model as TableMeta>::INDEXES
        .iter()
        .filter(|index| index.unique)
        .map(|index| index.columns.iter().map(|column| column.name).collect())
        .collect();

    let mut columns = Vec::with_capacity(<E::Model as TableMeta>::COLUMN_META.len());
    for meta in <E::Model as TableMeta>::COLUMN_META {
        let kind = CellKind::from_rust_type(meta.rust_type);
        let mut enum_codes = enum_codes::<E::Model>(meta.name);
        if enum_codes.is_empty() && matches!(kind, CellKind::Text) {
            enum_codes = enum_codes_from_comment(meta.comment);
        }
        // 枚举中文标签由实体在 `#[column_meta(labels = ...)]` 上声明，公共层只查表
        let declared = meta.labels;
        let enum_options = if enum_codes.is_empty() {
            declared
                .iter()
                .map(|(code, text)| ((*code).to_string(), (*text).to_string()))
                .collect::<Vec<_>>()
        } else {
            enum_codes
                .iter()
                .map(|code| {
                    let text = declared
                        .iter()
                        .find(|(declared_code, _)| *declared_code == *code)
                        .map(|(_, text)| *text)
                        .unwrap_or(*code);
                    ((*code).to_string(), text.to_string())
                })
                .collect::<Vec<_>>()
        };

        let fk_table = relation_table::<E>(meta.name)
            .or_else(|| foreign_table::<E::Model>(meta.name).map(str::to_string));
        let is_scope = scope_column == Some(meta.name);
        let importable = meta.grid_import
            && !meta.primary_key
            && !is_scope
            && !INTERNAL_COLUMNS.contains(&meta.name);

        columns.push(GridColumn {
            name: meta.name,
            header: header_of(meta.label, meta.comment),
            kind,
            // 归属列照常导出（渲染成名称，便于和列表对齐），但不参与导入；
            // `version` 是并发控制列，对读表的人没有任何意义，一律不进导出。
            export: !meta.primary_key
                && (!meta.grid_hidden || is_scope)
                && meta.name != "version",
            import: importable,
            required: importable && !meta.nullable && meta.default_value.is_none(),
            max_length: meta.max_length,
            min_length: meta.min_length,
            default_value: meta.default_value,
            enum_options,
            fk_table,
            scale: meta.grid_scale,
            zero_unlimited: meta.grid_zero_unlimited,
            naive_local: meta.grid_naive_local,
        });
    }

    // 自引用（父级）列：外键目标就是本表，导入需要第二轮回填。
    // `parent_id` 是平台约定列名，实体没补 Relation 时也认它。
    let has_parent = columns
        .iter()
        .any(|column| column.import
            && (column.fk_table.as_deref() == Some(table)
                || (column.name == "parent_id" && column.fk_table.is_none())));

    GridSpec {
        table,
        label,
        scope_column,
        columns,
        unique_sets,
        has_parent,
        has_external_id,
    }
}

/// 表中文名：优先用表注释，去掉结尾「表」字。
fn table_label(comment: &str) -> String {
    let trimmed = comment.trim();
    let stripped = trimmed.strip_suffix('表').unwrap_or(trimmed);
    stripped.trim().to_string()
}

/// 列中文表头：显式 `label` 优先，否则取注释首段（去掉冒号后的解释与括号）。
fn header_of(label: Option<&str>, comment: &str) -> String {
    if let Some(label) = label.map(str::trim).filter(|label| !label.is_empty()) {
        return label.to_string();
    }
    let first = comment
        .split(['：', ':', '（', '('])
        .next()
        .unwrap_or(comment)
        .trim();
    let first = first.split('，').next().unwrap_or(first).trim();
    // 通用规则：注释里「…内唯一的 / 归属 / 该表」都是修饰语，表头从最后一个修饰词之后取
    let mut trimmed = first;
    for separator in ["内唯一的", "唯一的", "归属", "该表"] {
        if let Some((_, rest)) = trimmed.rsplit_once(separator) {
            if !rest.trim().is_empty() {
                trimmed = rest.trim();
            }
        }
    }
    if trimmed.is_empty() {
        "列".to_string()
    } else {
        trimmed.to_string()
    }
}

/// 从 `CHECKS` 里解析 `col IN ('A','B')` 的取值集。
fn enum_codes<M: TableMeta>(column: &str) -> Vec<&'static str> {
    for check in <M as TableMeta>::CHECKS {
        let expression = check.expression;
        let Some((prefix, rest)) = expression.split_once(" IN (") else {
            continue;
        };
        if prefix.trim() != column {
            continue;
        }
        let Some(body) = rest.split(')').next() else {
            continue;
        };
        let mut codes = Vec::new();
        for raw in body.split(',') {
            let code = raw.trim().trim_matches('\'').trim();
            // 只认「整列都是枚举字面量」的表达式；含 OR / AND 的复杂 CHECK 跳过
            if code.is_empty() || !code.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
                codes.clear();
                break;
            }
            codes.push(code);
        }
        if !codes.is_empty() {
            return codes;
        }
    }
    Vec::new()
}

/// 单列外键 → 目标表名（仅处理 `xxx_id` 形式的单列外键）。
fn foreign_table<M: TableMeta>(column: &str) -> Option<&'static str> {
    if !column.ends_with("_id") || column == "id" {
        return None;
    }
    <M as TableMeta>::FOREIGN_KEYS
        .iter()
        .find(|fk| fk.columns.len() == 1 && fk.columns[0] == column)
        .map(|fk| fk.referenced_table)
}

/// 从 SeaORM `Relation` 推导外键目标表：`RelationDef::from_col` 就是外键列名。
fn relation_table<E>(column: &str) -> Option<String>
where
    E: GridEntity,
    E::Relation: RelationTrait + Iterable,
{
    E::Relation::iter().find_map(|relation| {
        let def = relation.def();
        let matched = def.from_col.iter().any(|iden| iden.to_string() == column);
        if !matched {
            return None;
        }
        match &def.to_tbl {
            sea_orm::sea_query::TableRef::Table(name, _) => Some(name.1.to_string()),
            _ => None,
        }
    })
}

/// 没写 CHECK 时，从注释里的 `ENABLED/DISABLED` 这种枚举串兜底推导。
///
/// 只接受「至少 2 个大写标识符」的注释，避免把普通说明文字当成枚举。
fn enum_codes_from_comment(comment: &'static str) -> Vec<&'static str> {
    let mut codes: Vec<&'static str> = Vec::new();
    for token in comment.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_')) {
        let valid = token.len() >= 3
            && token
                .chars()
                .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_');
        if valid && !codes.contains(&token) {
            codes.push(token);
        }
    }
    if codes.len() >= 2 {
        codes
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_prefers_label_and_trims_comment() {
        assert_eq!(header_of(Some("部门编码"), "组织内唯一的部门编码"), "部门编码");
        assert_eq!(
            header_of(None, "状态：ENABLED/DISABLED/MAINTENANCE"),
            "状态"
        );
        assert_eq!(header_of(None, "设备类型（BARRIER/GRATING）"), "设备类型");
    }

    #[test]
    fn table_label_drops_suffix() {
        assert_eq!(table_label("闸口（磅房）表"), "闸口（磅房）");
        assert_eq!(table_label("部门表"), "部门");
    }
}
