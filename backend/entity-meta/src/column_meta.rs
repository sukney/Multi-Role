//! 宏生成的列元数据结构（非 proc macro 代码，所以必须放在非 proc-macro crate 里共享）
//!
//! 为避免循环依赖，这里把它定义为一个独立的"普通"类型，由 `#[table_meta]` 引用。

/// 单个字段的运行时元数据（由 `#[table_meta]` 自动生成的常量数组元素类型）
#[derive(Clone, Copy, Debug)]
pub struct ColumnMeta {
    pub name: &'static str,
    pub comment: &'static str,
    /// 日志等场景使用的短名称；未设置时由调用方根据 comment 生成。
    pub label: Option<&'static str>,
    /// 是否在删除摘要中展示该字段。
    pub audit: bool,
    pub max_length: Option<usize>,
    pub min_length: Option<usize>,
    pub example: Option<&'static str>,
    pub format: Option<&'static str>,
    /// 显式 PostgreSQL 字段类型；未指定时由 auto_schema 的集中映射表推导。
    pub db_type: Option<&'static str>,
    /// 是否主键（来自 `#[column_meta(primary_key)]` 或 `#[sea_orm(primary_key)]`）。
    pub primary_key: bool,
    /// 是否允许为空（`Option<T>` 自动为 true，也可用 `nullable` 显式覆盖）。
    pub nullable: bool,
    /// Rust 类型标识（`i64` / `String` / `bool` / `DateTime` / `Json` / `Option<..>`），
    /// 供表格导入导出推导单元格类型。
    pub rust_type: &'static str,
    /// 不参与表格导出与导入模板（大字段、凭据、内部配置）。
    pub grid_hidden: bool,
    /// 是否允许通过导入写入；默认 true，`grid_import = false` 关闭。
    pub grid_import: bool,
    /// 归属列（按此列做隔离，如停车场的 lot_id）；由 `#[column_meta(scope)]` 标记。
    pub scope: bool,
    /// 是否进入列表的动态过滤白名单；由 `#[column_meta(filter)]` 标记。
    /// 置为 true 时 `#[table_meta]` 会自动为本实体生成 `DynamicFilterColumn` 实现，
    /// 过滤值类型由 `rust_type` 推导（String→Text、整数→Int、bool→Bool、日期→Date）。
    pub filterable: bool,
    /// 枚举中文标签 `(代码, 中文)`，由 `#[column_meta(labels = ...)]` 在实体上声明；
    /// 公共层只做查表渲染，不再内置任何业务字典。空数组表示「没有枚举标签」。
    pub labels: &'static [(&'static str, &'static str)],
    /// 小数位数（导出渲染用）。
    pub grid_scale: Option<u16>,
    /// 数值 0 显示为「不限」。
    pub grid_zero_unlimited: bool,
    /// 该时间列存的是「本地墙钟」而非 UTC：导出时不再做时区换算，原样输出。
    /// 由 `#[column_meta(grid_naive_local)]` 声明。
    pub grid_naive_local: bool,
    /// 数据库默认值字面量（如 0 / MIXED / now()），导入未填时使用。
    pub default_value: Option<&'static str>,
}
