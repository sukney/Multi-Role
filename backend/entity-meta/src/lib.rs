//! # entity-meta
//!
//! 属性宏：在字段上用 `#[column_meta(...)]` 一份声明，自动分发到：
//! - `#[doc = "..."]` — IDE 悬停 / rustdoc
//! - `#[sea_orm(...)]` — ORM 列类型 / 唯一约束 / 默认值 / 主键
//! - 可选 `label` — 日志等场景使用的短名称
//! - 可选 `scope` / `resource` — 自动注册 API 路径与实体的绑定
//! - `#[model_meta]` — 自动注册 DTO 模型与实体的绑定
//! - 模块级 `TABLE_COMMENT` / `TABLE_LABEL` / `COLUMN_META` 常量 — 迁移、日志和文档代码运行时读取
//!
//! # 例子
//!
//! ```ignore
//! use axboot_entity_meta::table_meta;
//! use sea_orm::entity::prelude::*;
//! use uuid::Uuid;
//!
//! #[table_meta(
//!     table_comment = "平台用户表",
//!     label = "用户",
//!     scope = "platform",
//!     resource = "users"
//! )]
//! #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
//! #[sea_orm(table_name = "platform_users")]
//! pub struct Model {
//!     #[column_meta(comment = "用户 UUID 主键", primary_key)]
//!     pub id: Uuid,
//!     #[column_meta(
//!         comment = "邮箱地址",
//!         max_length = 255,
//!         unique,
//!         example = "alice@example.com",
//!         format = "email"
//!     )]
//!     pub email: String,
//!     #[column_meta(comment = "密码哈希", max_length = 255)]
//!     pub password_hash: String,
//!     #[column_meta(comment = "用户姓名", max_length = 255, example = "张三")]
//!     pub name: Option<String>,
//!     #[column_meta(comment = "创建时间", default_value = "now()")]
//!     pub created_at: DateTime,
//!     #[column_meta(comment = "更新时间", default_value = "now()")]
//!     pub updated_at: DateTime,
//! }
//! ```

use proc_macro::TokenStream;
use proc_macro2::{Ident, Span};
use quote::quote;
use syn::{
    parse::Parser, parse_macro_input, parse_quote, punctuated::Punctuated, Attribute, Data,
    DeriveInput, Expr, Field, Fields, Lit, LitStr, Meta, Token, Type,
};

/// 从 `foo = "bar"` 形式解析字符串值
fn parse_name_value_string(meta: &Meta) -> Option<String> {
    if let Meta::NameValue(nv) = meta {
        if let syn::Expr::Lit(expr_lit) = &nv.value {
            if let Lit::Str(s) = &expr_lit.lit {
                return Some(s.value());
            }
        }
    }
    None
}

/// 从 `foo = 42` 形式解析整数值
fn parse_name_value_int(meta: &Meta) -> Option<usize> {
    if let Meta::NameValue(nv) = meta {
        if let syn::Expr::Lit(expr_lit) = &nv.value {
            if let Lit::Int(i) = &expr_lit.lit {
                return i.base10_parse::<usize>().ok();
            }
        }
    }
    None
}

#[derive(Default)]
struct TableMetaAttrs {
    table_comment: Option<String>,
    label: Option<String>,
    scope: Option<String>,
    resource: Option<String>,
    schema_scope: Option<String>,
    /// 参与关键字模糊查询的列名（`keyword = ["a", "b"]`），必须同时标了 `filter`。
    keyword: Vec<String>,
    partition: Option<PartitionAttrs>,
    indexes: Vec<IndexAttrs>,
    indexes_seen: bool,
    foreign_keys: Vec<ForeignKeyAttrs>,
    foreign_keys_seen: bool,
    checks: Vec<CheckAttrs>,
    checks_seen: bool,
}

#[derive(Default)]
struct PartitionAttrs {
    by: Option<String>,
    strategy: Option<String>,
    retention_days: Option<i64>,
    buckets: Option<i64>,
    values: Option<Vec<String>>,
}

#[derive(Debug)]
struct IndexAttrs {
    name: String,
    columns: Vec<(String, bool, Option<String>)>,
    unique: bool,
    /// 部分索引的 WHERE 谓词；全量索引为 None。
    predicate: Option<String>,
}

#[derive(Debug)]
struct ForeignKeyAttrs {
    name: String,
    columns: Vec<String>,
    referenced_table: String,
    referenced_columns: Vec<String>,
    on_delete: String,
}

#[derive(Debug)]
struct CheckAttrs {
    name: String,
    expression: String,
}

struct FieldInfo {
    rust_name: String,
    column_name: String,
    ty: Type,
    primary_key: bool,
    unique: bool,
}

impl TableMetaAttrs {
    fn parse(meta: Punctuated<Meta, Token![,]>) -> syn::Result<Self> {
        let mut attrs = Self::default();
        for meta in meta {
            if meta.path().is_ident("table_comment") {
                set_once(
                    &mut attrs.table_comment,
                    required_string(&meta, "table_comment")?,
                )?;
            } else if meta.path().is_ident("label") {
                set_once(&mut attrs.label, required_string(&meta, "label")?)?;
            } else if meta.path().is_ident("scope") {
                set_once(&mut attrs.scope, required_string(&meta, "scope")?)?;
            } else if meta.path().is_ident("resource") {
                set_once(&mut attrs.resource, required_string(&meta, "resource")?)?;
            } else if meta.path().is_ident("schema_scope") {
                set_once(
                    &mut attrs.schema_scope,
                    required_string(&meta, "schema_scope")?,
                )?;
            } else if meta.path().is_ident("keyword") {
                // 关键字模糊查询白名单：`keyword = ["plate", "reservation_no"]`
                attrs.keyword =
                    parse_string_array(name_value_expr(&meta, "keyword")?, "keyword")?;
            } else if meta.path().is_ident("partition_by")
                || meta.path().is_ident("partition_strategy")
                || meta.path().is_ident("partition_retention_days")
                || meta.path().is_ident("partition_buckets")
                || meta.path().is_ident("partition_values")
            {
                let partition = attrs.partition.get_or_insert_with(PartitionAttrs::default);
                if meta.path().is_ident("partition_by") {
                    set_once(&mut partition.by, required_string(&meta, "partition_by")?)?;
                } else if meta.path().is_ident("partition_strategy") {
                    set_once(
                        &mut partition.strategy,
                        required_string(&meta, "partition_strategy")?,
                    )?;
                } else if meta.path().is_ident("partition_retention_days") {
                    set_once(
                        &mut partition.retention_days,
                        required_int(&meta, "partition_retention_days")?,
                    )?;
                } else if meta.path().is_ident("partition_buckets") {
                    set_once(
                        &mut partition.buckets,
                        required_int(&meta, "partition_buckets")?,
                    )?;
                } else {
                    set_once(
                        &mut partition.values,
                        required_string_array(&meta, "partition_values")?,
                    )?;
                }
            } else if meta.path().is_ident("indexes") {
                if attrs.indexes_seen {
                    return Err(syn::Error::new_spanned(meta, "indexes 只能声明一次"));
                }
                let value = name_value_expr(&meta, "indexes")?;
                attrs.indexes = parse_indexes(value)?;
                attrs.indexes_seen = true;
            } else if meta.path().is_ident("foreign_keys") {
                if attrs.foreign_keys_seen {
                    return Err(syn::Error::new_spanned(meta, "foreign_keys 只能声明一次"));
                }
                let value = name_value_expr(&meta, "foreign_keys")?;
                attrs.foreign_keys = parse_foreign_keys(value)?;
                attrs.foreign_keys_seen = true;
            } else if meta.path().is_ident("checks") {
                if attrs.checks_seen {
                    return Err(syn::Error::new_spanned(meta, "checks 只能声明一次"));
                }
                let value = name_value_expr(&meta, "checks")?;
                attrs.checks = parse_checks(value)?;
                attrs.checks_seen = true;
            } else {
                return Err(syn::Error::new_spanned(meta, "未知的 table_meta 属性"));
            }
        }
        Ok(attrs)
    }
}

fn set_once<T>(slot: &mut Option<T>, value: T) -> syn::Result<()> {
    if slot.is_some() {
        return Err(syn::Error::new(Span::call_site(), "属性重复声明"));
    }
    *slot = Some(value);
    Ok(())
}

fn name_value_expr<'a>(meta: &'a Meta, name: &str) -> syn::Result<&'a Expr> {
    match meta {
        Meta::NameValue(value) => Ok(&value.value),
        _ => Err(syn::Error::new_spanned(
            meta,
            format!("{name} 必须使用 name = value 形式"),
        )),
    }
}

fn required_string(meta: &Meta, name: &str) -> syn::Result<String> {
    match name_value_expr(meta, name)? {
        Expr::Lit(expr) => match &expr.lit {
            Lit::Str(value) => Ok(value.value()),
            _ => Err(syn::Error::new_spanned(
                meta,
                format!("{name} 必须是字符串"),
            )),
        },
        _ => Err(syn::Error::new_spanned(
            meta,
            format!("{name} 必须是字符串字面量"),
        )),
    }
}

fn required_int(meta: &Meta, name: &str) -> syn::Result<i64> {
    match name_value_expr(meta, name)? {
        Expr::Lit(expr) => match &expr.lit {
            Lit::Int(value) => value.base10_parse(),
            _ => Err(syn::Error::new_spanned(meta, format!("{name} 必须是整数"))),
        },
        _ => Err(syn::Error::new_spanned(
            meta,
            format!("{name} 必须是整数字面量"),
        )),
    }
}

fn required_string_array(meta: &Meta, name: &str) -> syn::Result<Vec<String>> {
    let Expr::Array(values) = name_value_expr(meta, name)? else {
        return Err(syn::Error::new_spanned(
            meta,
            format!("{name} 必须是字符串数组"),
        ));
    };
    values
        .elems
        .iter()
        .map(|value| match value {
            Expr::Lit(expr) => match &expr.lit {
                Lit::Str(value) => Ok(value.value()),
                _ => Err(syn::Error::new_spanned(value, "列表值必须是字符串")),
            },
            _ => Err(syn::Error::new_spanned(value, "列表值必须是字符串字面量")),
        })
        .collect()
}

fn assignment_name_value(expr: &Expr) -> syn::Result<(&syn::Path, &Expr)> {
    let Expr::Assign(assign) = expr else {
        return Err(syn::Error::new_spanned(
            expr,
            "索引参数必须使用 name = value 形式",
        ));
    };
    let Expr::Path(path) = assign.left.as_ref() else {
        return Err(syn::Error::new_spanned(
            assign.left.as_ref(),
            "索引参数名无效",
        ));
    };
    Ok((&path.path, assign.right.as_ref()))
}

fn expr_string(expr: &Expr, name: &str) -> syn::Result<String> {
    match expr {
        Expr::Lit(expr) => match &expr.lit {
            Lit::Str(value) => Ok(value.value()),
            _ => Err(syn::Error::new_spanned(
                expr,
                format!("{name} 必须是字符串"),
            )),
        },
        _ => Err(syn::Error::new_spanned(
            expr,
            format!("{name} 必须是字符串字面量"),
        )),
    }
}

fn parse_indexes(expr: &Expr) -> syn::Result<Vec<IndexAttrs>> {
    let Expr::Array(indexes) = expr else {
        return Err(syn::Error::new_spanned(expr, "indexes 必须是数组"));
    };
    indexes.elems.iter().map(parse_index).collect()
}

fn parse_index(expr: &Expr) -> syn::Result<IndexAttrs> {
    let Expr::Call(call) = expr else {
        return Err(syn::Error::new_spanned(
            expr,
            "索引必须使用 index(...) 形式",
        ));
    };
    let Expr::Path(function) = call.func.as_ref() else {
        return Err(syn::Error::new_spanned(
            &call.func,
            "索引必须使用 index(...)",
        ));
    };
    if function
        .path
        .segments
        .last()
        .is_none_or(|segment| segment.ident != "index")
    {
        return Err(syn::Error::new_spanned(
            &call.func,
            "索引必须使用 index(...)",
        ));
    }
    let mut name = None;
    let mut columns = None;
    let mut unique = false;
    let mut unique_seen = false;
    let mut predicate = None;
    for arg in &call.args {
        if let Expr::Path(path) = arg {
            if path.path.is_ident("unique") {
                if unique_seen {
                    return Err(syn::Error::new_spanned(arg, "unique 重复声明"));
                }
                unique = true;
                unique_seen = true;
                continue;
            }
        }
        let (key, value) = assignment_name_value(arg)?;
        if key.is_ident("name") {
            set_once(&mut name, expr_string(value, "name")?)?;
        } else if key.is_ident("columns") {
            let parsed = parse_index_columns(value)?;
            set_once(&mut columns, parsed)?;
        } else if key.is_ident("unique") {
            let Expr::Lit(expr) = value else {
                return Err(syn::Error::new_spanned(
                    value,
                    "unique 必须是 true 或 false",
                ));
            };
            let Lit::Bool(value) = &expr.lit else {
                return Err(syn::Error::new_spanned(
                    value,
                    "unique 必须是 true 或 false",
                ));
            };
            if unique_seen {
                return Err(syn::Error::new_spanned(value, "unique 重复声明"));
            }
            unique = value.value;
            unique_seen = true;
        } else if key.is_ident("predicate") {
            let text = expr_string(value, "索引谓词")?;
            if text.trim().is_empty() {
                return Err(syn::Error::new_spanned(
                    key,
                    "索引谓词不能为空（全量索引直接省略 predicate）",
                ));
            }
            set_once(&mut predicate, text)?;
        } else {
            return Err(syn::Error::new_spanned(key, "未知的索引参数"));
        }
    }
    Ok(IndexAttrs {
        name: name.ok_or_else(|| syn::Error::new_spanned(expr, "索引缺少 name"))?,
        columns: columns.ok_or_else(|| syn::Error::new_spanned(expr, "索引缺少 columns"))?,
        unique,
        predicate,
    })
}

fn parse_index_columns(expr: &Expr) -> syn::Result<Vec<(String, bool, Option<String>)>> {
    let Expr::Array(columns) = expr else {
        return Err(syn::Error::new_spanned(expr, "columns 必须是数组"));
    };
    columns
        .elems
        .iter()
        .map(|column| {
            if let Expr::Call(call) = column {
                if !matches!(call.func.as_ref(), Expr::Path(path) if path.path.is_ident("expr"))
                    || call.args.len() != 1
                {
                    return Err(syn::Error::new_spanned(
                        column,
                        "表达式索引列必须使用 expr(表达式) 形式",
                    ));
                }
                let expression = expr_string(&call.args[0], "索引表达式")?;
                if expression.trim().is_empty() {
                    return Err(syn::Error::new_spanned(column, "索引表达式不能为空"));
                }
                return Ok((expression.clone(), false, Some(expression)));
            }
            let Expr::Tuple(tuple) = column else {
                return Err(syn::Error::new_spanned(
                    column,
                    "索引列必须使用 (名称, 方向) 元组或 expr(表达式)",
                ));
            };
            if tuple.elems.len() != 2 {
                return Err(syn::Error::new_spanned(
                    tuple,
                    "索引列元组必须包含名称和方向",
                ));
            }
            let name = expr_string(&tuple.elems[0], "索引列名")?;
            let direction = expr_string(&tuple.elems[1], "索引方向")?;
            let descending = match direction.as_str() {
                "asc" => false,
                "desc" => true,
                _ => {
                    return Err(syn::Error::new_spanned(
                        column,
                        "索引方向仅支持 asc 或 desc",
                    ))
                }
            };
            Ok((name, descending, None))
        })
        .collect()
}

fn parse_foreign_keys(expr: &Expr) -> syn::Result<Vec<ForeignKeyAttrs>> {
    let Expr::Array(keys) = expr else {
        return Err(syn::Error::new_spanned(expr, "foreign_keys 必须是数组"));
    };
    keys.elems
        .iter()
        .map(|key| {
            let Expr::Call(call) = key else {
                return Err(syn::Error::new_spanned(
                    key,
                    "外键必须使用 foreign_key(...) 形式",
                ));
            };
            if !matches!(call.func.as_ref(), Expr::Path(path) if path.path.is_ident("foreign_key"))
            {
                return Err(syn::Error::new_spanned(
                    key,
                    "外键必须使用 foreign_key(...)",
                ));
            }
            let mut name = None;
            let mut columns = None;
            let mut referenced_table = None;
            let mut referenced_columns = None;
            let mut on_delete = None;
            for arg in &call.args {
                let (key, value) = assignment_name_value(arg)?;
                if key.is_ident("name") {
                    set_once(&mut name, expr_string(value, "name")?)?;
                } else if key.is_ident("columns") {
                    set_once(&mut columns, parse_string_array(value, "columns")?)?;
                } else if key.is_ident("referenced_table") {
                    set_once(
                        &mut referenced_table,
                        expr_string(value, "referenced_table")?,
                    )?;
                } else if key.is_ident("referenced_columns") {
                    set_once(
                        &mut referenced_columns,
                        parse_string_array(value, "referenced_columns")?,
                    )?;
                } else if key.is_ident("on_delete") {
                    set_once(&mut on_delete, expr_string(value, "on_delete")?)?;
                } else {
                    return Err(syn::Error::new_spanned(key, "未知的外键参数"));
                }
            }
            Ok(ForeignKeyAttrs {
                name: name.ok_or_else(|| syn::Error::new_spanned(key, "外键缺少 name"))?,
                columns: columns.ok_or_else(|| syn::Error::new_spanned(key, "外键缺少 columns"))?,
                referenced_table: referenced_table
                    .ok_or_else(|| syn::Error::new_spanned(key, "外键缺少 referenced_table"))?,
                referenced_columns: referenced_columns
                    .ok_or_else(|| syn::Error::new_spanned(key, "外键缺少 referenced_columns"))?,
                on_delete: on_delete.unwrap_or_else(|| "no_action".to_string()),
            })
        })
        .collect()
}

fn parse_checks(expr: &Expr) -> syn::Result<Vec<CheckAttrs>> {
    let Expr::Array(checks) = expr else {
        return Err(syn::Error::new_spanned(expr, "checks 必须是数组"));
    };
    checks
        .elems
        .iter()
        .map(|check| {
            let Expr::Call(call) = check else {
                return Err(syn::Error::new_spanned(
                    check,
                    "检查约束必须使用 check(...) 形式",
                ));
            };
            if !matches!(call.func.as_ref(), Expr::Path(path) if path.path.is_ident("check")) {
                return Err(syn::Error::new_spanned(
                    check,
                    "检查约束必须使用 check(...)",
                ));
            }
            let mut name = None;
            let mut expression = None;
            for arg in &call.args {
                let (key, value) = assignment_name_value(arg)?;
                if key.is_ident("name") {
                    set_once(&mut name, expr_string(value, "name")?)?;
                } else if key.is_ident("expression") {
                    set_once(&mut expression, expr_string(value, "expression")?)?;
                } else {
                    return Err(syn::Error::new_spanned(key, "未知的检查约束参数"));
                }
            }
            Ok(CheckAttrs {
                name: name.ok_or_else(|| syn::Error::new_spanned(check, "检查约束缺少 name"))?,
                expression: expression
                    .ok_or_else(|| syn::Error::new_spanned(check, "检查约束缺少 expression"))?,
            })
        })
        .collect()
}

fn parse_string_array(expr: &Expr, name: &str) -> syn::Result<Vec<String>> {
    let Expr::Array(values) = expr else {
        return Err(syn::Error::new_spanned(
            expr,
            format!("{name} 必须是字符串数组"),
        ));
    };
    values
        .elems
        .iter()
        .map(|value| expr_string(value, name))
        .collect()
}

fn sea_orm_value(attrs: &[Attribute], key: &str) -> Option<String> {
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("sea_orm")) {
        let Meta::List(list) = &attr.meta else {
            continue;
        };
        let Ok(nested) = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
        else {
            continue;
        };
        for meta in nested {
            if meta.path().is_ident(key) {
                return parse_name_value_string(&meta);
            }
        }
    }
    None
}

fn column_meta_flag(attrs: &[Attribute], key: &str) -> bool {
    attrs.iter().any(|attr| {
        if !attr.path().is_ident("column_meta") {
            return false;
        }
        let Meta::List(list) = &attr.meta else {
            return false;
        };
        list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            .is_ok_and(|nested| nested.iter().any(|meta| meta.path().is_ident(key)))
    })
}

fn collect_fields(input: &DeriveInput) -> syn::Result<Vec<FieldInfo>> {
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(input, "table_meta 只能用于结构体"));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(syn::Error::new_spanned(
            input,
            "table_meta 结构体必须使用命名字段",
        ));
    };
    fields
        .named
        .iter()
        .map(|field| {
            let rust_name = field
                .ident
                .as_ref()
                .ok_or_else(|| syn::Error::new_spanned(field, "字段缺少名称"))?
                .to_string();
            Ok(FieldInfo {
                column_name: sea_orm_value(&field.attrs, "column_name")
                    .unwrap_or_else(|| rust_name.clone()),
                rust_name,
                ty: field.ty.clone(),
                primary_key: column_meta_flag(&field.attrs, "primary_key")
                    || sea_orm_flag(&field.attrs, "primary_key"),
                unique: column_meta_flag(&field.attrs, "unique")
                    || sea_orm_flag(&field.attrs, "unique"),
            })
        })
        .collect()
}

fn sea_orm_flag(attrs: &[Attribute], key: &str) -> bool {
    attrs.iter().any(|attr| {
        if !attr.path().is_ident("sea_orm") {
            return false;
        }
        let Meta::List(list) = &attr.meta else {
            return false;
        };
        list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            .is_ok_and(|nested| nested.iter().any(|meta| meta.path().is_ident(key)))
    })
}

fn resolve_column<'a>(
    name: &str,
    fields: &'a [FieldInfo],
    span: impl quote::ToTokens,
) -> syn::Result<&'a FieldInfo> {
    let matches: Vec<_> = fields
        .iter()
        .filter(|field| field.rust_name == name || field.column_name == name)
        .collect();
    match matches.as_slice() {
        [field] => Ok(field),
        [] => Err(syn::Error::new_spanned(
            span,
            format!("字段 {name} 不存在于实体中"),
        )),
        _ => Err(syn::Error::new_spanned(
            span,
            format!("字段 {name} 的匹配不明确"),
        )),
    }
}

fn scope_tokens(scope: &str) -> syn::Result<proc_macro2::TokenStream> {
    match scope {
        "platform" => Ok(quote!(
            crate::shared::entity_metadata::EntityScope::Platform
        )),
        _ => Err(syn::Error::new(
            Span::call_site(),
            "table_meta scope 仅支持 platform",
        )),
    }
}

fn validate_partition(
    attrs: &PartitionAttrs,
    scope: Option<&str>,
    fields: &[FieldInfo],
) -> syn::Result<proc_macro2::TokenStream> {
    if scope.is_none() {
        return Err(syn::Error::new(
            Span::call_site(),
            "声明分区时必须设置 scope",
        ));
    }
    let by = attrs
        .by
        .as_ref()
        .ok_or_else(|| syn::Error::new(Span::call_site(), "声明分区时必须设置 partition_by"))?;
    let strategy = attrs.strategy.as_ref().ok_or_else(|| {
        syn::Error::new(Span::call_site(), "声明分区时必须设置 partition_strategy")
    })?;
    let column = resolve_column(by, fields, by)?;
    let (strategy_tokens, retention, buckets, values) = match strategy.as_str() {
        "range_day" | "range_month" | "range_year" => {
            if !is_temporal_type(&column.ty) {
                return Err(syn::Error::new_spanned(
                    &column.ty,
                    "时间 RANGE 分区键必须是日期时间字段",
                ));
            }
            if attrs.buckets.is_some() || attrs.values.is_some() {
                return Err(syn::Error::new(
                    Span::call_site(),
                    "RANGE 分区不能声明 buckets 或 values",
                ));
            }
            let retention = match attrs.retention_days {
                None => quote!(None),
                Some(days) if days < 0 => {
                    return Err(syn::Error::new(
                        Span::call_site(),
                        "partition_retention_days 不能为负数",
                    ))
                }
                Some(days) => {
                    let days = i32::try_from(days).map_err(|_| {
                        syn::Error::new(Span::call_site(), "partition_retention_days 超出 i32 范围")
                    })?;
                    quote!(Some(#days))
                }
            };
            let strategy = match strategy.as_str() {
                "range_day" => quote!(crate::shared::table_meta::PartitionStrategy::RangeDay),
                "range_month" => quote!(crate::shared::table_meta::PartitionStrategy::RangeMonth),
                _ => quote!(crate::shared::table_meta::PartitionStrategy::RangeYear),
            };
            (strategy, retention, quote!(None), quote!(&[]))
        }
        "hash" => {
            if attrs.retention_days.is_some() || attrs.values.is_some() {
                return Err(syn::Error::new(
                    Span::call_site(),
                    "HASH 分区不能声明 retention_days 或 values",
                ));
            }
            let buckets = attrs.buckets.ok_or_else(|| {
                syn::Error::new(Span::call_site(), "HASH 分区必须声明 partition_buckets")
            })?;
            if buckets <= 0 {
                return Err(syn::Error::new(
                    Span::call_site(),
                    "partition_buckets 必须大于 0",
                ));
            }
            let buckets = u32::try_from(buckets).map_err(|_| {
                syn::Error::new(Span::call_site(), "partition_buckets 超出 u32 范围")
            })?;
            (
                quote!(crate::shared::table_meta::PartitionStrategy::Hash),
                quote!(None),
                quote!(Some(#buckets)),
                quote!(&[]),
            )
        }
        "list" => {
            if attrs.retention_days.is_some() || attrs.buckets.is_some() {
                return Err(syn::Error::new(
                    Span::call_site(),
                    "LIST 分区不能声明 retention_days 或 buckets",
                ));
            }
            let values = attrs.values.as_ref().ok_or_else(|| {
                syn::Error::new(Span::call_site(), "LIST 分区必须声明 partition_values")
            })?;
            if values.is_empty() {
                return Err(syn::Error::new(
                    Span::call_site(),
                    "partition_values 不能为空",
                ));
            }
            let mut unique_values = Vec::new();
            for value in values {
                if !unique_values.contains(value) {
                    unique_values.push(value.clone());
                }
            }
            if unique_values.len() != values.len() {
                return Err(syn::Error::new(
                    Span::call_site(),
                    "partition_values 不能重复",
                ));
            }
            (
                quote!(crate::shared::table_meta::PartitionStrategy::List),
                quote!(None),
                quote!(None),
                quote!(&[#(#values),*]),
            )
        }
        _ => {
            return Err(syn::Error::new(
                Span::call_site(),
                "partition_strategy 仅支持 range_day/range_month/range_year/hash/list",
            ))
        }
    };
    let partition_column = &column.column_name;
    if fields
        .iter()
        .any(|field| field.unique && field.column_name != *partition_column)
    {
        return Err(syn::Error::new(
            Span::call_site(),
            "分区表的单列唯一约束必须位于分区键上",
        ));
    }
    Ok(quote!(Some(crate::shared::table_meta::PartitionMeta {
        column: #partition_column,
        strategy: #strategy_tokens,
        retention_days: #retention,
        buckets: #buckets,
        values: #values,
    })))
}

fn is_temporal_type(ty: &Type) -> bool {
    let Type::Path(path) = ty else { return false };
    path.path.segments.last().is_some_and(|segment| {
        matches!(
            segment.ident.to_string().to_ascii_lowercase().as_str(),
            "date"
                | "datetime"
                | "datetimeutc"
                | "datetimewithtimezone"
                | "timestamp"
                | "timestampwithtimezone"
        )
    })
}

fn validate_indexes(
    indexes: &[IndexAttrs],
    partition_column: Option<&str>,
    fields: &[FieldInfo],
) -> syn::Result<proc_macro2::TokenStream> {
    let mut names = Vec::new();
    let mut definitions = Vec::new();
    let mut index_tokens = Vec::new();
    for index in indexes {
        if index.name.is_empty() || index.name.len() > 63 || !valid_identifier(&index.name) {
            return Err(syn::Error::new(
                Span::call_site(),
                "索引名必须是非空 PostgreSQL 标识符且不超过 63 字节",
            ));
        }
        if names.contains(&index.name) {
            return Err(syn::Error::new(
                Span::call_site(),
                format!("索引名 {} 重复", index.name),
            ));
        }
        if index.columns.is_empty() {
            return Err(syn::Error::new(Span::call_site(), "索引至少需要一列"));
        }
        let mut definition = Vec::new();
        let mut actual_columns = Vec::new();
        let mut column_tokens = Vec::new();
        for (name, descending, expression) in &index.columns {
            if let Some(expression) = expression {
                definition.push((name.clone(), *descending));
                column_tokens.push(quote!(crate::shared::table_meta::IndexColumnMeta {
                    name: #name,
                    descending: #descending,
                    expression: Some(#expression),
                }));
                continue;
            }
            let field = resolve_column(name, fields, name)?;
            definition.push((field.column_name.clone(), *descending));
            actual_columns.push(field.column_name.as_str());
            let column_name = &field.column_name;
            column_tokens.push(quote!(crate::shared::table_meta::IndexColumnMeta {
                name: #column_name,
                descending: #descending,
                expression: None,
            }));
        }
        if definitions
            .iter()
            .any(|(existing, predicate)| existing == &definition && predicate == &index.predicate)
        {
            return Err(syn::Error::new(Span::call_site(), "不允许重复的索引定义"));
        }
        if index.unique {
            if let Some(partition_column) = partition_column {
                if !actual_columns.contains(&partition_column) {
                    return Err(syn::Error::new(
                        Span::call_site(),
                        "分区表的唯一索引必须包含分区键",
                    ));
                }
            }
            let mut primary_columns: Vec<_> = fields
                .iter()
                .filter(|field| field.primary_key)
                .map(|field| field.column_name.as_str())
                .collect();
            if let Some(partition_column) = partition_column {
                if !primary_columns.contains(&partition_column) {
                    primary_columns.push(partition_column);
                }
            }
            if !primary_columns.is_empty()
                && primary_columns.len() == actual_columns.len()
                && primary_columns
                    .iter()
                    .all(|column| actual_columns.contains(column))
            {
                return Err(syn::Error::new(
                    Span::call_site(),
                    "主键不能通过 indexes 重复声明",
                ));
            }
        }
        names.push(index.name.clone());
        definitions.push((definition.clone(), index.predicate.clone()));
        let name = &index.name;
        let unique = index.unique;
        let predicate = match &index.predicate {
            Some(predicate) => {
                let predicate = predicate.as_str();
                quote!(Some(#predicate))
            }
            None => quote!(None),
        };
        index_tokens.push(quote!(crate::shared::table_meta::IndexMeta {
            name: #name,
            columns: &[#(#column_tokens),*],
            unique: #unique,
            predicate: #predicate,
        }));
    }
    Ok(quote!(&[#(#index_tokens),*]))
}

fn validate_foreign_keys(
    keys: &[ForeignKeyAttrs],
    fields: &[FieldInfo],
) -> syn::Result<proc_macro2::TokenStream> {
    let mut names = Vec::new();
    let mut tokens = Vec::new();
    for key in keys {
        if key.name.is_empty() || key.name.len() > 63 || !valid_identifier(&key.name) {
            return Err(syn::Error::new_spanned(
                &key.name,
                "外键名必须是非空 PostgreSQL 标识符且不超过 63 字节",
            ));
        }
        if names.contains(&key.name) {
            return Err(syn::Error::new_spanned(
                &key.name,
                format!("外键名 {} 重复", key.name),
            ));
        }
        if key.columns.is_empty() || key.columns.len() != key.referenced_columns.len() {
            return Err(syn::Error::new_spanned(
                &key.name,
                "外键两侧列数必须相同且不能为空",
            ));
        }
        if !valid_identifier(&key.referenced_table) {
            return Err(syn::Error::new_spanned(
                &key.referenced_table,
                "外键引用表名无效",
            ));
        }
        for column in &key.columns {
            resolve_column(column, fields, column)?;
        }
        let action = match key.on_delete.as_str() {
            "no_action" => quote!(crate::shared::table_meta::ForeignKeyAction::NoAction),
            "restrict" => quote!(crate::shared::table_meta::ForeignKeyAction::Restrict),
            "cascade" => quote!(crate::shared::table_meta::ForeignKeyAction::Cascade),
            "set_null" => quote!(crate::shared::table_meta::ForeignKeyAction::SetNull),
            "set_default" => quote!(crate::shared::table_meta::ForeignKeyAction::SetDefault),
            _ => {
                return Err(syn::Error::new_spanned(
                    &key.on_delete,
                    "未知的 on_delete 策略",
                ))
            }
        };
        let name = &key.name;
        let columns = &key.columns;
        let referenced_table = &key.referenced_table;
        let referenced_columns = &key.referenced_columns;
        names.push(key.name.clone());
        tokens.push(quote!(crate::shared::table_meta::ForeignKeyMeta {
            name: #name,
            columns: &[#(#columns),*],
            referenced_table: #referenced_table,
            referenced_columns: &[#(#referenced_columns),*],
            on_delete: #action,
        }));
    }
    Ok(quote!(&[#(#tokens),*]))
}

fn validate_checks(checks: &[CheckAttrs]) -> syn::Result<proc_macro2::TokenStream> {
    let mut names = Vec::new();
    let mut tokens = Vec::new();
    for check in checks {
        if check.name.is_empty() || check.name.len() > 63 || !valid_identifier(&check.name) {
            return Err(syn::Error::new_spanned(&check.name, "检查约束名无效"));
        }
        if names.contains(&check.name) {
            return Err(syn::Error::new_spanned(
                &check.name,
                format!("检查约束名 {} 重复", check.name),
            ));
        }
        if check.expression.trim().is_empty() {
            return Err(syn::Error::new_spanned(
                &check.expression,
                "检查约束表达式不能为空",
            ));
        }
        let name = &check.name;
        let expression = &check.expression;
        names.push(check.name.clone());
        tokens.push(quote!(crate::shared::table_meta::CheckMeta {
            name: #name,
            expression: #expression,
        }));
    }
    Ok(quote!(&[#(#tokens),*]))
}

fn valid_identifier(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

/// `#[table_meta(...)]` — 生成表、列、索引和分区元数据。
#[proc_macro_attribute]
pub fn table_meta(attr: TokenStream, item: TokenStream) -> TokenStream {
    let meta = parse_macro_input!(attr with Punctuated::<Meta, Token![,]>::parse_terminated);
    let attrs = match TableMetaAttrs::parse(meta) {
        Ok(attrs) => attrs,
        Err(error) => return error.to_compile_error().into(),
    };
    let mut input = parse_macro_input!(item as DeriveInput);
    let model = input.ident.clone();
    let fields = match collect_fields(&input) {
        Ok(fields) => fields,
        Err(error) => return error.to_compile_error().into(),
    };
    let partition = match &attrs.partition {
        Some(partition) => match validate_partition(partition, attrs.scope.as_deref(), &fields) {
            Ok(partition) => partition,
            Err(error) => return error.to_compile_error().into(),
        },
        None => quote!(None),
    };
    let partition_column = attrs.partition.as_ref().and_then(|partition| {
        partition
            .by
            .as_deref()
            .and_then(|name| resolve_column(name, &fields, name).ok())
            .map(|field| field.column_name.as_str())
    });
    let indexes = match validate_indexes(&attrs.indexes, partition_column, &fields) {
        Ok(indexes) => indexes,
        Err(error) => return error.to_compile_error().into(),
    };
    let foreign_keys = match validate_foreign_keys(&attrs.foreign_keys, &fields) {
        Ok(foreign_keys) => foreign_keys,
        Err(error) => return error.to_compile_error().into(),
    };
    let checks = match validate_checks(&attrs.checks) {
        Ok(checks) => checks,
        Err(error) => return error.to_compile_error().into(),
    };
    let scope = match &attrs.scope {
        Some(scope) => match scope_tokens(scope) {
            Ok(scope) => scope,
            Err(error) => return error.to_compile_error().into(),
        },
        None => quote! {},
    };
    let resource = &attrs.resource;
    let registration = match (&attrs.scope, resource) {
        (Some(_), Some(resource)) => quote! {
            ::inventory::submit! {
                crate::shared::entity_metadata::EntityRegistration {
                    scope: #scope,
                    resource: #resource,
                    metadata: crate::shared::entity_metadata::EntityMetadata {
                        columns: COLUMN_META,
                        label: TABLE_LABEL,
                    },
                }
            }
        },
        (None, None) => quote! {},
        _ => quote!(compile_error!(
            "table_meta 的 scope 和 resource 必须同时设置"
        )),
    };
    let table = sea_orm_value(&input.attrs, "table_name").ok_or_else(|| {
        syn::Error::new_spanned(
            &input,
            "table_meta 实体必须声明 #[sea_orm(table_name = \"...\")]",
        )
    });
    let table = match table {
        Ok(table) => table,
        Err(error) => return error.to_compile_error().into(),
    };
    let schema = match sea_orm_value(&input.attrs, "schema_name") {
        Some(schema) => quote!(Some(#schema)),
        None => quote!(None),
    };
    let schema_scope = match attrs.schema_scope.as_deref() {
        Some("platform") => Some(quote!(crate::shared::auto_schema::TableSchemaScope::Public)),
        Some("both") => Some(quote!(crate::shared::auto_schema::TableSchemaScope::Both)),
        Some(_) => {
            return syn::Error::new_spanned(
                &input,
                "table_meta schema_scope 仅支持 platform 或 both",
            )
            .to_compile_error()
            .into();
        }
        None => match attrs.scope.as_deref() {
            Some("platform") => Some(quote!(crate::shared::auto_schema::TableSchemaScope::Public)),
            None => Some(quote!(crate::shared::auto_schema::TableSchemaScope::Both)),
            Some(_) => {
                return syn::Error::new_spanned(&input, "table_meta scope 仅支持 platform")
                    .to_compile_error()
                    .into();
            }
        },
    };
    let entity = syn::Ident::new("Entity", Span::call_site());
    let table_registration = match schema_scope {
        Some(schema_scope) => quote! {
            ::inventory::submit! {
                crate::shared::auto_schema::TableRegistration {
                    scope: #schema_scope,
                    schema: #schema,
                    table: #table,
                    ensure: crate::shared::auto_schema::ensure_entity_table::<#entity>,
                    ensure_constraints: crate::shared::auto_schema::ensure_entity_constraints::<#entity>,
                }
            }
        },
        None => quote! {},
    };
    let partition_registration = match (&attrs.scope, &attrs.partition) {
        (Some(_), Some(_)) => quote! {
            ::inventory::submit! {
                crate::shared::entity_metadata::PartitionRegistration {
                    table: #table,
                    metadata: #partition.unwrap(),
                }
            }
        },
        _ => quote! {},
    };

    let table_comment = attrs.table_comment.unwrap_or_default();
    let table_label = attrs.label.unwrap_or_default();
    let mut names: Vec<LitStr> = Vec::new();
    let mut comments: Vec<LitStr> = Vec::new();
    let mut labels: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut audits: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut max_lengths: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut min_lengths: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut examples: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut formats: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut db_types: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut primary_keys: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut nullables: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut rust_types: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut grid_hiddens: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut grid_imports: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut scopes: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut filterables: Vec<proc_macro2::TokenStream> = Vec::new();
    // 动态过滤白名单：标了 `filter` 的列按 Rust 类型推导 ValueKind，生成 match 分支
    let mut filter_arms: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut filter_names: Vec<String> = Vec::new();
    let mut label_lists: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut grid_scales: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut grid_zeroes: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut grid_naive_locals: Vec<proc_macro2::TokenStream> = Vec::new();
    let mut default_values: Vec<proc_macro2::TokenStream> = Vec::new();
    if let Data::Struct(data_struct) = &mut input.data {
        if let Fields::Named(fields_named) = &mut data_struct.fields {
            for field in fields_named.named.iter_mut() {
                if let Some(col) = process_field(field) {
                    names.push(LitStr::new(&col.name, Span::call_site()));
                    comments.push(LitStr::new(&col.comment, Span::call_site()));
                    labels.push(col.label);
                    audits.push(col.audit);
                    max_lengths.push(col.max_length);
                    min_lengths.push(col.min_length);
                    examples.push(col.example);
                    formats.push(col.format);
                    db_types.push(col.db_type);
                    primary_keys.push(col.primary_key);
                    nullables.push(col.nullable);
                    rust_types.push(col.rust_type);
                    grid_hiddens.push(col.grid_hidden);
                    grid_imports.push(col.grid_import);
                    scopes.push(col.scope);
                    filterables.push(col.filterable);
                    if let Some(kind) = col.filter_kind {
                        let variant = field
                            .ident
                            .as_ref()
                            .map(|ident| camel_case(&ident.to_string()))
                            .unwrap_or_default();
                        let name_lit = LitStr::new(&col.name, Span::call_site());
                        let kind_ident = Ident::new(kind, Span::call_site());
                        let variant_ident = Ident::new(&variant, Span::call_site());
                        filter_arms.push(quote!(
                            #name_lit => ::core::option::Option::Some((
                                <#entity as sea_orm::EntityTrait>::Column::#variant_ident,
                                crate::shared::query::ValueKind::#kind_ident,
                            )),
                        ));
                        filter_names.push(col.name.clone());
                    }
                    label_lists.push(col.labels);
                    grid_scales.push(col.grid_scale);
                    grid_zeroes.push(col.grid_zero_unlimited);
        grid_naive_locals.push(col.grid_naive_local);
                    default_values.push(col.default_value);
                }
            }
        }
    }

    // 表名来自 `#[sea_orm(table_name = "...")]`，供 `shared/grid` 拼 SQL
    let table_name = input
        .attrs
        .iter()
        .find_map(|attr| {
            if !attr.path().is_ident("sea_orm") {
                return None;
            }
            let Meta::List(list) = &attr.meta else {
                return None;
            };
            list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                .ok()?
                .into_iter()
                .find(|meta| meta.path().is_ident("table_name"))
                .and_then(|meta| parse_name_value_string(&meta))
        })
        .unwrap_or_default();
    let table_name_lit = LitStr::new(&table_name, Span::call_site());

    // 列名 → Column 变体：供 `shared/grid` 泛型拼 SELECT / INSERT（无需模块手写）
    let grid_arms: Vec<proc_macro2::TokenStream> = fields
        .iter()
        .map(|field| {
            let column_name = LitStr::new(&field.column_name, Span::call_site());
            let variant = Ident::new(&camel_case(&field.rust_name), Span::call_site());
            quote!(#column_name => Some(<Self as sea_orm::EntityTrait>::Column::#variant),)
        })
        .collect();

    // 只有真正的 SeaORM 实体（带 `#[sea_orm(table_name = ...)]`）才生成表格能力，
    // 纯 DTO 结构体（只做 INSERT 的日志表等）不参与导入导出。
    let grid_impl = if table_name.is_empty() {
        quote! {}
    } else {
        quote! {
            impl crate::shared::grid::GridEntity for #entity {
                fn table_name() -> &'static str {
                    #table_name_lit
                }
                fn column_of(name: &str) -> Option<<Self as sea_orm::EntityTrait>::Column> {
                    match name {
                        #(#grid_arms)*
                        _ => None,
                    }
                }
            }
        }
    };

    // 动态过滤实现：只在列上标了 `filter` 的实体生成。
    // 这是唯一的实现入口，仓内已不再有手写白名单。
    let keyword_lits: Vec<LitStr> = attrs
        .keyword
        .iter()
        .map(|name| LitStr::new(name, Span::call_site()))
        .collect();
    let keyword_errors: Vec<proc_macro2::TokenStream> = attrs
        .keyword
        .iter()
        .filter(|name| !filter_names.contains(name))
        .map(|name| {
            let lit = LitStr::new(name, Span::call_site());
            quote!(compile_error!(concat!("keyword 列未标 filter：", #lit));)
        })
        .collect();
    let filter_impl = if table_name.is_empty() || filter_arms.is_empty() {
        quote! {}
    } else {
        quote! {
            impl crate::shared::query::DynamicFilterColumn
                for <#entity as sea_orm::EntityTrait>::Column
            {
                fn resolve(
                    field: &str,
                ) -> ::core::option::Option<(Self, crate::shared::query::ValueKind)> {
                    match field {
                        #(#filter_arms)*
                        _ => ::core::option::Option::None,
                    }
                }
                fn keyword_fields() -> ::std::vec::Vec<&'static str> {
                    ::std::vec![#(#keyword_lits),*]
                }
            }
        }
    };

    quote! {
        #input

        /// 表级中文注释（由 `#[table_meta]` 自动生成）
        pub const TABLE_COMMENT: &str = #table_comment;
        /// 表级短名称，用于操作日志等场景。
        pub const TABLE_LABEL: &str = #table_label;
        /// 列元数据（由 `#[table_meta]` 自动生成）
        pub const COLUMN_META: &[crate::entities::ColumnMeta] = &[
            #(crate::entities::ColumnMeta {
                name: #names,
                comment: #comments,
                label: #labels,
                audit: #audits,
                max_length: #max_lengths,
                min_length: #min_lengths,
                example: #examples,
                format: #formats,
                db_type: #db_types,
                primary_key: #primary_keys,
                nullable: #nullables,
                rust_type: #rust_types,
                grid_hidden: #grid_hiddens,
                grid_import: #grid_imports,
                scope: #scopes,
                filterable: #filterables,
                labels: #label_lists,
                grid_scale: #grid_scales,
                grid_zero_unlimited: #grid_zeroes,
            grid_naive_local: #grid_naive_locals,
                default_value: #default_values,
            },)*
        ];
        /// 列级中文注释（为了与旧代码兼容保留的视图）
        pub const COLUMN_COMMENTS: &[(&str, &str)] = &[#((#names, #comments),)*];

        impl crate::shared::table_meta::TableMeta for #model {
            const TABLE_COMMENT: &'static str = TABLE_COMMENT;
            const COLUMN_META: &'static [crate::entities::ColumnMeta] = COLUMN_META;
            const COLUMN_COMMENTS: &'static [(&str, &str)] = COLUMN_COMMENTS;
            const PARTITION: Option<crate::shared::table_meta::PartitionMeta> = #partition;
            const INDEXES: &'static [crate::shared::table_meta::IndexMeta] = #indexes;
            const FOREIGN_KEYS: &'static [crate::shared::table_meta::ForeignKeyMeta] = #foreign_keys;
            const CHECKS: &'static [crate::shared::table_meta::CheckMeta] = #checks;
        }
        #registration
        #partition_registration
        #table_registration

        #grid_impl

        #filter_impl
        #(#keyword_errors)*
    }
    .into()
}

/// `lot_id` → `LotId`，与 `DeriveEntityModel` 生成的 Column 变体命名一致。
fn camel_case(name: &str) -> String {
    name.split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

/// `#[model_meta(scope = "platform", resource = "...")]` — 注册 DTO 与实体的绑定。
///
/// DTO 名称由宏自动读取，不需要在中央注册表中重复声明。
#[proc_macro_attribute]
pub fn model_meta(attr: TokenStream, item: TokenStream) -> TokenStream {
    let meta = parse_macro_input!(attr with Punctuated::<Meta, Token![,]>::parse_terminated);
    let mut scope: Option<String> = None;
    let mut resource: Option<String> = None;
    for m in meta {
        if m.path().is_ident("scope") {
            scope = parse_name_value_string(&m);
        } else if m.path().is_ident("resource") {
            resource = parse_name_value_string(&m);
        }
    }

    let input = parse_macro_input!(item as DeriveInput);
    let model = input.ident.clone();
    let registration = match (scope, resource) {
        (Some(scope), Some(resource)) => {
            let scope = match scope.as_str() {
                "platform" => quote!(crate::shared::entity_metadata::EntityScope::Platform),
                _ => quote!(compile_error!("model_meta scope 仅支持 platform")),
            };
            quote! {
                ::inventory::submit! {
                    crate::shared::entity_metadata::ModelRegistration {
                        model: stringify!(#model),
                        scope: #scope,
                        resource: #resource,
                    }
                }
            }
        }
        (None, None) => quote!(compile_error!("model_meta 必须设置 scope 和 resource")),
        _ => quote!(compile_error!(
            "model_meta 的 scope 和 resource 必须同时设置"
        )),
    };

    quote! {
        #input
        #registration
    }
    .into()
}

struct ProcessedField {
    name: String,
    comment: String,
    label: proc_macro2::TokenStream,
    audit: proc_macro2::TokenStream,
    max_length: proc_macro2::TokenStream,
    min_length: proc_macro2::TokenStream,
    example: proc_macro2::TokenStream,
    format: proc_macro2::TokenStream,
    db_type: proc_macro2::TokenStream,
    primary_key: proc_macro2::TokenStream,
    nullable: proc_macro2::TokenStream,
    rust_type: proc_macro2::TokenStream,
    grid_hidden: proc_macro2::TokenStream,
    grid_import: proc_macro2::TokenStream,
    scope: proc_macro2::TokenStream,
    filterable: proc_macro2::TokenStream,
    /// 过滤值类型（Text/Int/Bool/Date），仅当该列标了 `filter` 时存在。
    filter_kind: Option<&'static str>,
    labels: proc_macro2::TokenStream,
    grid_scale: proc_macro2::TokenStream,
    grid_zero_unlimited: proc_macro2::TokenStream,
    grid_naive_local: proc_macro2::TokenStream,
    default_value: proc_macro2::TokenStream,
}

/// 类型是否为 `Option<..>`（决定 nullable 默认值）。
fn type_is_option(ty: &Type) -> bool {
    quote!(#ty).to_string().replace(' ', "").starts_with("Option<")
}

/// 去掉 `Option<..>` 后的 Rust 类型标识，供表格导入导出推导单元格类型。
fn rust_type_of(ty: &Type) -> String {
    let raw = quote!(#ty).to_string().replace(' ', "");
    let inner = raw
        .strip_prefix("Option<")
        .and_then(|rest| rest.strip_suffix('>'))
        .unwrap_or(raw.as_str());
    inner.to_string()
}

/// 由 Rust 类型推导动态过滤的取值类型；不认识的类型（JSON、Decimal 等）返回 None，
/// 调用方据此直接报 `filter` 用法错误，避免把无法比较的列放进白名单。
fn value_kind_of(rust_type: &str) -> Option<&'static str> {
    let ty = rust_type.replace(' ', "");
    // 可空列先剥掉 `Option<...>` 外壳，再按内层类型判断（`Option<i64>` 必须推出 Int）。
    let ty = match ty.strip_prefix("Option<").and_then(|t| t.strip_suffix('>')) {
        Some(inner) => inner.to_string(),
        None => ty,
    };
    if ty.contains("DateTime") || ty.ends_with("NaiveDate") || ty == "Date" {
        Some("Date")
    } else if ty == "bool" {
        Some("Bool")
    } else if matches!(
        ty.as_str(),
        "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "f32" | "f64"
    ) {
        Some("Int")
    } else if ty.contains("String") || ty.contains("str") {
        Some("Text")
    } else {
        None
    }
}

/// 解析 `labels` 属性，生成 `&'static [(代码, 中文)]`：
/// - 字面量：`labels = "ENABLED=启用,DISABLED=停用"`（`=` 前后空白忽略，缺 `=` 视为代码即标签）
/// - 常量：`labels = LABELS_STATUS`（引用本模块内定义的同类型常量，避免多表重复抄写）
fn parse_labels(m: &Meta) -> Option<proc_macro2::TokenStream> {
    let Meta::NameValue(pair) = m else {
        return None;
    };
    match &pair.value {
        Expr::Lit(lit) => match &lit.lit {
            Lit::Str(value) => {
                let mut pairs: Vec<proc_macro2::TokenStream> = Vec::new();
                for item in value.value().split(',') {
                    let item = item.trim();
                    if item.is_empty() {
                        continue;
                    }
                    let (code, text) = item.split_once('=').unwrap_or((item, item));
                    let code = LitStr::new(code.trim(), Span::call_site());
                    let text = LitStr::new(text.trim(), Span::call_site());
                    pairs.push(quote!((#code, #text)));
                }
                Some(quote!(&[#(#pairs),*]))
            }
            _ => None,
        },
        expr => {
            let expr = quote!(#expr);
            Some(quote!(#expr))
        }
    }
}

fn parse_bool_like(m: &Meta) -> Option<bool> {
    match m {
        Meta::Path(_) => Some(true),
        Meta::NameValue(pair) => match &pair.value {
            Expr::Lit(lit) => match &lit.lit {
                Lit::Bool(value) => Some(value.value()),
                Lit::Str(value) => Some(value.value().eq_ignore_ascii_case("true")),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// 对单个字段：
/// - 解析 `#[column_meta(...)]`
/// - 移除它
/// - 注入等价的 `#[doc = "..."]` 和 `#[sea_orm(...)]`
/// - 返回常量生成所需的全部字面量
fn process_field(field: &mut Field) -> Option<ProcessedField> {
    let mut comment: Option<String> = None;
    let mut label: Option<String> = None;
    let mut audit = false;
    let mut max_length: Option<usize> = None;
    let mut min_length: Option<usize> = None;
    let mut example: Option<String> = None;
    let mut format: Option<String> = None;
    let mut db_type: Option<String> = None;
    let mut unique = false;
    let mut primary_key = false;
    let mut default_value: Option<String> = None;
    let mut nullable_override: Option<bool> = None;
    let mut grid_hidden = false;
    let mut grid_import = true;
    let mut grid_import_explicit = false;
    let mut scope = false;
    let mut filterable = false;
    let mut labels: Option<proc_macro2::TokenStream> = None;
    let mut grid_scale: Option<usize> = None;
    let mut grid_zero_unlimited = false;
    let mut grid_naive_local = false;

    // 暂存 sea_orm 需要注入的内容（键 -> 字符串化参数）
    let mut sea_orm_extra: Vec<String> = Vec::new();

    // 遍历现有的属性列表，把 `#[column_meta(...)]` 挑出来处理，其他原样保留
    let original_attrs = std::mem::take(&mut field.attrs);
    for attr in original_attrs {
        if attr.path().is_ident("column_meta") {
            if let Meta::List(list) = &attr.meta {
                if let Ok(nested) =
                    list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                {
                    for m in nested {
                        let path = m.path();
                        if path.is_ident("comment") {
                            comment = parse_name_value_string(&m);
                        } else if path.is_ident("label") {
                            label = parse_name_value_string(&m);
                        } else if path.is_ident("audit") {
                            audit = true;
                        } else if path.is_ident("max_length") {
                            max_length = parse_name_value_int(&m);
                        } else if path.is_ident("min_length") {
                            min_length = parse_name_value_int(&m);
                        } else if path.is_ident("unique") {
                            unique = true;
                        } else if path.is_ident("primary_key") {
                            primary_key = true;
                        } else if path.is_ident("default_value") {
                            default_value = parse_name_value_string(&m);
                        } else if path.is_ident("example") {
                            example = parse_name_value_string(&m);
                        } else if path.is_ident("format") {
                            format = parse_name_value_string(&m);
                        } else if path.is_ident("db_type") {
                            db_type = parse_name_value_string(&m);
                        } else if path.is_ident("nullable") {
                            nullable_override = parse_bool_like(&m);
                        } else if path.is_ident("grid_hidden") {
                            grid_hidden = true;
                        } else if path.is_ident("grid_import") {
                            grid_import = parse_bool_like(&m).unwrap_or(true);
                            grid_import_explicit = true;
                        } else if path.is_ident("scope") {
                            // 归属列：该表按这一列做隔离（如停车场），公共层不写死列名
                            scope = true;
                        } else if path.is_ident("filter") {
                            // 进入动态过滤白名单：`#[table_meta]` 据此生成 DynamicFilterColumn
                            filterable = true;
                        } else if path.is_ident("labels") {
                            // 枚举中文标签：`labels = "CODE=中文,CODE2=中文2"` 或 `labels = 某常量`
                            labels = parse_labels(&m);
                        } else if path.is_ident("grid_scale") {
                            grid_scale = parse_name_value_int(&m);
                        } else if path.is_ident("grid_zero_unlimited") {
                            grid_zero_unlimited = true;
                        } else if path.is_ident("grid_naive_local") {
                            // 本地墙钟时间列：导出不做时区换算，原样输出
                            grid_naive_local = true;
                        }
                    }
                }
            }
        } else {
            field.attrs.push(attr);
        }
    }

    // `#[sea_orm(primary_key)]` 同样算主键（历史字段只标在 sea_orm 属性上）
    if !primary_key && sea_orm_flag(&field.attrs, "primary_key") {
        primary_key = true;
    }

    // ---------- 没有 column_meta 不处理 ----------
    if comment.is_none()
        && label.is_none()
        && !audit
        && max_length.is_none()
        && min_length.is_none()
        && !unique
        && !primary_key
        && default_value.is_none()
        && db_type.is_none()
        && nullable_override.is_none()
        && !grid_hidden
        && !grid_import_explicit
        && !scope
        && !filterable
        && labels.is_none()
        && grid_scale.is_none()
        && !grid_zero_unlimited
        && !grid_naive_local
    {
        return None;
    }

    // ---------- 组装 sea_orm 注入 ----------
    // 已经写过 `#[sea_orm(primary_key)]` 的字段不能再注入一次，
    // 否则 SeaORM 会把同一列算两遍，主键类型变成 `(i64, i64)`。
    if primary_key && !sea_orm_flag(&field.attrs, "primary_key") {
        sea_orm_extra.push("primary_key".to_string());
        sea_orm_extra.push("auto_increment = false".to_string());
    }
    if unique && !sea_orm_flag(&field.attrs, "unique") {
        sea_orm_extra.push("unique".to_string());
    }
    if let Some(v) = &default_value {
        // 原始字符串 r#"..."#：无需转义双引号。sea_orm 期望 default_value = "值"
        let escaped = v.replace('"', "\\\"");
        sea_orm_extra.push(format!(r#"default_value = "{}""#, escaped));
    }
    if let Some(n) = max_length {
        // sea_query::StringLen 的变体是 `N(u32)` / `None`，不是 `Option`。
        // 为了避免展开处 `N` 不在作用域的问题，显式写完整枚举路径。
        sea_orm_extra.push(format!(
            r#"column_type = "String(sea_orm::sea_query::StringLen::N({}))""#,
            n
        ));
    }

    if !sea_orm_extra.is_empty() {
        // 用 Attribute::parse_outer 从 tokens 构造完整的 #[sea_orm(...) ] 属性
        // (syn::Attribute 没有直接实现 Parse trait，不能用 syn::parse_str 直接解析)
        let joined = sea_orm_extra.join(", ");
        let outer = format!("#[sea_orm({})]", joined);
        let tokens: proc_macro2::TokenStream = outer.parse().unwrap();
        let attrs: Vec<Attribute> = Attribute::parse_outer.parse2(tokens).unwrap();
        if let Some(attr) = attrs.into_iter().next() {
            field.attrs.push(attr);
        }
    }

    // ---------- 组装 doc 注入 ----------
    if let Some(comment) = &comment {
        let doc: Attribute = parse_quote!(#[doc = #comment]);
        field.attrs.push(doc);
    }

    // ---------- 返回给常量生成 ----------
    let name = sea_orm_value(&field.attrs, "column_name").unwrap_or_else(|| {
        field
            .ident
            .as_ref()
            .map(|ident| ident.to_string())
            .unwrap_or_default()
    });
    let comment = comment.unwrap_or_default();
    let nullable = nullable_override.unwrap_or_else(|| type_is_option(&field.ty));
    let rust_type = rust_type_of(&field.ty);

    let label_ts = match &label {
        Some(s) => quote!(Some(#s)),
        None => quote!(None),
    };
    let audit_ts = quote!(#audit);
    let max_ts = match max_length {
        Some(n) => quote!(Some(#n)),
        None => quote!(None),
    };
    let min_ts = match min_length {
        Some(n) => quote!(Some(#n)),
        None => quote!(None),
    };
    let example_ts = match &example {
        Some(s) => quote!(Some(#s)),
        None => quote!(None),
    };
    let format_ts = match &format {
        Some(s) => quote!(Some(#s)),
        None => quote!(None),
    };
    let db_type_ts = match &db_type {
        Some(s) => quote!(Some(#s)),
        None => quote!(None),
    };
    let primary_key_ts = quote!(#primary_key);
    let nullable_ts = quote!(#nullable);
    let rust_type_lit = LitStr::new(&rust_type, Span::call_site());
    let rust_type_ts = quote!(#rust_type_lit);
    let grid_hidden_ts = quote!(#grid_hidden);
    let grid_import_ts = quote!(#grid_import);
    let scope_ts = quote!(#scope);
    let filterable_ts = quote!(#filterable);
    let filter_kind = if filterable {
        value_kind_of(&rust_type)
    } else {
        None
    };
    let labels_ts = match &labels {
        Some(ts) => ts.clone(),
        None => quote!(&[]),
    };
    let grid_scale_ts = match grid_scale {
        Some(n) => quote!(Some(#n as u16)),
        None => quote!(None),
    };
    let grid_zero_ts = quote!(#grid_zero_unlimited);
    let grid_naive_local_ts = quote!(#grid_naive_local);
    let default_value_ts = match &default_value {
        Some(value) => quote!(Some(#value)),
        None => quote!(None),
    };

    Some(ProcessedField {
        name,
        comment,
        label: label_ts,
        audit: audit_ts,
        max_length: max_ts,
        min_length: min_ts,
        example: example_ts,
        format: format_ts,
        db_type: db_type_ts,
        primary_key: primary_key_ts,
        nullable: nullable_ts,
        rust_type: rust_type_ts,
        grid_hidden: grid_hidden_ts,
        grid_import: grid_import_ts,
        scope: scope_ts,
        filterable: filterable_ts,
        filter_kind,
        labels: labels_ts,
        grid_scale: grid_scale_ts,
        grid_zero_unlimited: grid_zero_ts,
        grid_naive_local: grid_naive_local_ts,
        default_value: default_value_ts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields() -> Vec<FieldInfo> {
        collect_fields(&syn::parse_quote! {
            struct Model {
                #[column_meta(primary_key)]
                id: i64,
                owner_id: i64,
                #[sea_orm(column_name = "created_on")]
                created_at: chrono::DateTime,
                status: String,
                time_only: chrono::NaiveTime,
            }
        })
        .unwrap()
    }

    fn parse_attrs(source: &str) -> syn::Result<TableMetaAttrs> {
        Punctuated::<Meta, Token![,]>::parse_terminated
            .parse_str(source)
            .and_then(TableMetaAttrs::parse)
    }

    fn validate(source: &str) -> syn::Result<(proc_macro2::TokenStream, proc_macro2::TokenStream)> {
        let attrs = parse_attrs(source)?;
        let fields = fields();
        let partition = match &attrs.partition {
            Some(partition) => validate_partition(partition, attrs.scope.as_deref(), &fields)?,
            None => quote!(None),
        };
        let partition_column = attrs.partition.as_ref().and_then(|partition| {
            partition.by.as_deref().and_then(|name| {
                resolve_column(name, &fields, name)
                    .ok()
                    .map(|field| field.column_name.as_str())
            })
        });
        let indexes = validate_indexes(&attrs.indexes, partition_column, &fields)?;
        Ok((partition, indexes))
    }

    fn assert_invalid(source: &str, expected: &str) {
        let error = validate(source).expect_err(source);
        assert!(error.to_string().contains(expected), "{error}");
    }

    #[test]
    fn partition_validation_rejects_incomplete_or_conflicting_parameters() {
        for (source, expected) in [
            ("partition_by=\"created_at\", partition_strategy=\"range_day\"", "scope"),
            ("scope=\"platform\", partition_strategy=\"range_day\"", "partition_by"),
            ("scope=\"platform\", partition_by=\"missing\", partition_strategy=\"range_day\"", "不存在"),
            ("scope=\"platform\", partition_by=\"status\", partition_strategy=\"range_day\"", "日期时间"),
            ("scope=\"platform\", partition_by=\"time_only\", partition_strategy=\"range_day\"", "日期时间"),
            ("scope=\"platform\", partition_by=\"created_at\", partition_strategy=\"range_day\", partition_retention_days=-1", "不能为负数"),
            ("scope=\"platform\", partition_by=\"created_at\", partition_strategy=\"range_day\", partition_buckets=2", "不能声明"),
            ("scope=\"platform\", partition_by=\"owner_id\", partition_strategy=\"hash\"", "必须声明"),
            ("scope=\"platform\", partition_by=\"owner_id\", partition_strategy=\"hash\", partition_buckets=0", "大于 0"),
            ("scope=\"platform\", partition_by=\"status\", partition_strategy=\"list\", partition_values=[]", "不能为空"),
            ("scope=\"platform\", partition_by=\"status\", partition_strategy=\"list\", partition_values=[\"same\",\"same\"]", "不能重复"),
            ("scope=\"platform\", partition_by=\"status\", partition_strategy=\"unknown\"", "仅支持"),
        ] {
            assert_invalid(source, expected);
        }
    }

    #[test]
    fn index_validation_rejects_invalid_definitions() {
        let long_name = "x".repeat(64);
        let long_source =
            format!("indexes=[index(name=\"{long_name}\", columns=[(\"id\",\"asc\")])]");
        for (source, expected) in [
            ("indexes=[index(name=\"\", columns=[(\"id\",\"asc\")])]", "索引名"),
            (long_source.as_str(), "索引名"),
            ("indexes=[index(name=\"bad-name\", columns=[(\"id\",\"asc\")])]", "索引名"),
            ("indexes=[index(name=\"idx_missing\", columns=[(\"missing\",\"asc\")])]", "不存在"),
            ("indexes=[index(name=\"idx_same\", columns=[(\"id\",\"asc\")]), index(name=\"idx_same\", columns=[(\"status\",\"asc\")])]", "重复"),
            ("indexes=[index(name=\"idx_bad_direction\", columns=[(\"id\",\"sideways\")])]", "方向"),
            ("indexes=[index(name=\"idx_duplicate\", columns=[(\"id\",\"asc\")]), index(name=\"idx_duplicate_2\", columns=[(\"id\",\"asc\")])]", "重复的索引定义"),
            ("indexes=[index(name=\"idx_primary\", columns=[(\"id\",\"asc\")], unique)]", "主键"),
            ("scope=\"platform\", partition_by=\"created_at\", partition_strategy=\"range_day\", indexes=[index(name=\"idx_unique\", columns=[(\"status\",\"asc\")], unique)]", "分区键"),
            ("scope=\"platform\", partition_by=\"created_at\", partition_strategy=\"range_day\", indexes=[index(name=\"idx_primary_composite\", columns=[(\"id\",\"asc\"),(\"created_at\",\"desc\")], unique)]", "主键"),
            ("indexes=[index(name=\"idx_unique\", columns=[(\"id\",\"asc\")], unique = false, unique)]", "unique 重复"),
            ("indexes=[index(name=\"idx_empty_predicate\", columns=[(\"id\",\"asc\")], predicate = \"  \")]", "谓词不能为空"),
            ("indexes=[index(name=\"idx_bad_predicate\", columns=[(\"id\",\"asc\")], predicate = 1)]", "必须是字符串"),
        ] {
            assert_invalid(source, expected);
        }
        assert!(parse_attrs("indexes=[], indexes=[]").is_err());
    }

    #[test]
    fn valid_metadata_resolves_actual_column_names_and_unique_forms() {
        let source = "scope=\"platform\", partition_by=\"created_at\", partition_strategy=\"range_day\", \
            indexes=[index(name=\"idx_created\", columns=[(\"created_at\",\"desc\")]), \
            index(name=\"idx_unique\", columns=[(\"owner_id\",\"asc\"),(\"created_at\",\"desc\")], unique = true)]";
        let (partition, indexes) = validate(source).unwrap();
        assert!(partition.to_string().contains("created_on"));
        assert!(indexes.to_string().contains("created_on"));
        assert!(indexes.to_string().replace(' ', "").contains("unique:true"));

        let attrs = parse_attrs(
            "indexes=[index(name=\"idx_plain\", columns=[(\"id\",\"asc\")], unique = false)]",
        )
        .unwrap();
        assert!(!attrs.indexes[0].unique);
        assert!(
            parse_attrs(
                "indexes=[index(name=\"idx_bare_unique\", columns=[(\"id\",\"asc\")], unique)]"
            )
            .unwrap()
            .indexes[0]
                .unique
        );
    }

    #[test]
    fn partial_index_predicate_is_preserved_and_may_share_columns() {
        let attrs = parse_attrs(
            "indexes=[index(name=\"idx_alive\", columns=[(\"id\",\"asc\")], predicate = \"status <> 'deleted'\"), \
             index(name=\"idx_all\", columns=[(\"id\",\"asc\")])]",
        )
        .unwrap();
        assert_eq!(
            attrs.indexes[0].predicate.as_deref(),
            Some("status <> 'deleted'")
        );
        assert_eq!(attrs.indexes[1].predicate, None);
        // 相同列集：全量索引与部分索引语义不同，不应被判为重复定义。
        let (_, indexes) = validate(
            "indexes=[index(name=\"idx_alive\", columns=[(\"id\",\"asc\")], predicate = \"status <> 'deleted'\"), \
             index(name=\"idx_all\", columns=[(\"id\",\"asc\")])]",
        )
        .unwrap();
        let sql = indexes.to_string().replace(' ', "");
        assert!(sql.contains("predicate:Some(\"status<>'deleted'\")"));
        assert!(sql.contains("name:\"idx_all\","));
    }
}
