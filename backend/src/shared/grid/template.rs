//! 导入模板：后端生成 xlsx（表头 + 枚举下拉 + 关系下拉）。
//!
//! 主表固定在第一个 sheet（Excel 打开即落在主表，导入也只读它）；
//! 关系表一律放在主表之后并隐藏，用定义名称（named range）供数据验证引用。

use crate::shared::db::AppState;
use crate::shared::errors::{AppError, AppResult};
use crate::shared::grid::spec;
use crate::shared::grid::{CellKind, GridEntity, GridScope, relation};
use crate::shared::table_meta::TableMeta;
use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::Response;
use rust_xlsxwriter::{
    Color, DataValidation, DataValidationErrorStyle, DataValidationRule, Format, FormatAlign,
    Formula, Workbook,
};
use std::collections::HashMap;

/// 模板里预留的空白行（数据验证覆盖到这一行）。
const TEMPLATE_ROWS: u32 = 2000;

pub async fn template_xlsx<E>(
    state: &AppState,
    scope: Option<GridScope>,
) -> AppResult<Response>
where
    E: GridEntity,
    E::Model: TableMeta,
{
    let spec = spec::build::<E>();
    if spec.scope_column.is_some() && scope.is_none() {
        return Err(AppError::Validation("该表按归属列隔离，缺少归属值".into()));
    }
    let columns: Vec<_> = spec.import_columns().cloned().collect();
    if columns.is_empty() {
        return Err(AppError::Validation("该表没有可导入的列".into()));
    }

    // 关系下拉数据：按外键表预加载（一张表一次查询）
    let mut relations: HashMap<&'static str, Vec<(String, String)>> = HashMap::new();
    for column in &columns {
        let Some(table) = column.fk_table.as_deref() else {
            continue;
        };
        if relations.contains_key(column.name) {
            continue;
        }
        let map = relation::load(&state.public_db, table, scope).await?;
        let options: Vec<(String, String)> = map
            .entries
            .iter()
            .map(|(code, display)| (code.clone(), format!("{code} ｜ {display}")))
            .collect();
        relations.insert(column.name, options);
    }

    let mut workbook = Workbook::new();
    let header_format = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xF2F3F5))
        .set_border(rust_xlsxwriter::FormatBorder::Thin)
        .set_align(FormatAlign::Center);
    let text_format = Format::new().set_num_format("@");
    // 整数列用数字格式（0），避免整列文本格式导致 Excel 把数字当字符串
    let int_format = Format::new().set_num_format("0");

    // ① 主表先建：Excel 打开就落在主表，sheet 顺序也与导入读取规则一致
    let sheet_name = sheet_name_of(&spec.label);
    {
        let worksheet = workbook.add_worksheet();
        worksheet
            .set_name(&sheet_name)
            .map_err(|error| AppError::internal(format!("创建工作表失败：{error}")))?;
        worksheet
            .set_freeze_panes(1, 0)
            .map_err(|error| AppError::internal(format!("冻结表头失败：{error}")))?;
        for (index, column) in columns.iter().enumerate() {
            let col = index as u16;
            worksheet
                .write_string_with_format(0, col, &column.header, &header_format)
                .map_err(|error| AppError::internal(format!("写表头失败：{error}")))?;
            let width = (column.header.chars().count() as f64 * 1.6 + 6.0).max(10.0);
            worksheet
                .set_column_width(col, width)
                .map_err(|error| AppError::internal(format!("设置列宽失败：{error}")))?;
            // 外键列（如所属车队）走关系下拉、单元格值为文本，保持文本格式；纯整数列用数字格式
            let column_format = if matches!(column.kind, CellKind::Int) && column.fk_table.is_none() {
                &int_format
            } else {
                &text_format
            };
            worksheet
                .set_column_format(col, column_format)
                .map_err(|error| AppError::internal(error.to_string()))?;
        }
    }

    // ② 关系表放主表之后并隐藏；每个 sheet 的借用在本轮结束即释放
    let mut relation_sheets: HashMap<&'static str, (String, String)> = HashMap::new();
    for column in &columns {
        let Some(options) = relations.get(column.name) else {
            continue;
        };
        if options.is_empty() {
            continue;
        }
        let name = sheet_name_of(&format!("关系-{}", column.header));
        let defined_name = format!("fk_{}", column.name);
        {
            let sheet = workbook.add_worksheet();
            sheet
                .set_name(&name)
                .map_err(|error| AppError::internal(format!("创建关系表失败：{error}")))?;
            sheet
                .write_string_with_format(0, 0, "编码", &header_format)
                .map_err(|error| AppError::internal(error.to_string()))?;
            sheet
                .write_string_with_format(0, 1, "编码｜名称", &header_format)
                .map_err(|error| AppError::internal(error.to_string()))?;
            for (row, (code, display)) in options.iter().enumerate() {
                let row = row as u32 + 1;
                sheet
                    .write_string_with_format(row, 0, code, &text_format)
                    .map_err(|error| AppError::internal(error.to_string()))?;
                sheet
                    .write_string(row, 1, display)
                    .map_err(|error| AppError::internal(error.to_string()))?;
            }
            sheet.set_hidden(true);
        }
        let last_row = options.len() as u32 + 1;
        workbook
            .define_name(&defined_name, &format!("='{name}'!$B$2:$B${last_row}"))
            .map_err(|error| AppError::internal(format!("定义名称失败：{error}")))?;
        relation_sheets.insert(column.name, (name, defined_name));
    }

    // ③ 回到主表写数据验证（枚举内联 + 关系引用定义名称）
    {
        let worksheet = workbook
            .worksheet_from_index(0)
            .map_err(|error| AppError::internal(format!("定位主工作表失败：{error}")))?;
        for (index, column) in columns.iter().enumerate() {
            let col = index as u16;

            // 校验优先级：枚举下拉 > 外键关系下拉 > 整数校验 > 布尔下拉
            if !column.enum_options.is_empty() {
                let labels: Vec<String> = column
                    .enum_options
                    .iter()
                    .map(|(_, label)| label.clone())
                    .collect();
                let validation = DataValidation::new()
                    .allow_list_strings(&labels)
                    .map_err(|error| AppError::internal(format!("生成下拉失败：{error}")))?;
                worksheet
                    .add_data_validation(1, col, TEMPLATE_ROWS, col, &validation)
                    .map_err(|error| AppError::internal(format!("写入下拉失败：{error}")))?;
            } else if let Some((_, defined_name)) = relation_sheets.get(column.name) {
                let validation = DataValidation::new()
                    .allow_list_formula(Formula::new(format!("={defined_name}")));
                worksheet
                    .add_data_validation(1, col, TEMPLATE_ROWS, col, &validation)
                    .map_err(|error| AppError::internal(format!("写入关系下拉失败：{error}")))?;
            } else if column.kind == CellKind::Int && column.fk_table.is_none() {
                // 纯整数列（如轴数/车长宽高/载重）：Excel 录入时即拒绝文字、小数
                let validation = build_int_validation(&column.header)
                    .map_err(|error| AppError::internal(format!("生成整数校验失败：{error}")))?;
                worksheet
                    .add_data_validation(1, col, TEMPLATE_ROWS, col, &validation)
                    .map_err(|error| AppError::internal(format!("写入整数校验失败：{error}")))?;
            } else if column.kind == CellKind::Bool {
                let validation = DataValidation::new()
                    .allow_list_strings(&["是", "否"])
                    .map_err(|error| AppError::internal(format!("生成布尔下拉失败：{error}")))?
                    .set_input_title("布尔值")
                    .map_err(|error| AppError::internal(format!("生成布尔下拉失败：{error}")))?
                    .set_input_message(format!("「{}」请选择 是 或 否", column.header))
                    .map_err(|error| AppError::internal(format!("生成布尔下拉失败：{error}")))?
                    .set_error_style(DataValidationErrorStyle::Stop)
                    .set_error_title("输入类型错误")
                    .map_err(|error| AppError::internal(format!("生成布尔下拉失败：{error}")))?
                    .set_error_message(format!("「{}」只能填 是 或 否", column.header))
                    .map_err(|error| AppError::internal(format!("生成布尔下拉失败：{error}")))?;
                worksheet
                    .add_data_validation(1, col, TEMPLATE_ROWS, col, &validation)
                    .map_err(|error| AppError::internal(format!("写入布尔下拉失败：{error}")))?;
            }
        }
    }

    let buffer = workbook
        .save_to_buffer()
        .map_err(|error| AppError::internal(format!("生成 xlsx 失败：{error}")))?;

    let file_name = format!("{}导入模板.xlsx", spec.label);
    let encoded =
        percent_encoding::utf8_percent_encode(&file_name, percent_encoding::NON_ALPHANUMERIC)
            .to_string();
    let mut response = Response::new(Body::from(buffer));
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            // 同上：ASCII 兜底名 + filename* 中文名
            "attachment; filename=\"import-template.xlsx\"; filename*=UTF-8''{encoded}"
        ))
        .map_err(|error| AppError::internal(error.to_string()))?,
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

/// 工作表名：去掉 Excel 非法字符并截断到 31 字符。
fn sheet_name_of(label: &str) -> String {
    let cleaned: String = label
        .chars()
        .filter(|ch| !matches!(ch, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
        .collect();
    cleaned.chars().take(31).collect()
}

/// 整数列数据验证：Excel 录入时只接受整数，输入中文 / 小数 / 符号立即弹出 Stop 拦截。
///
/// 范围取 i32 全区间（Excel 原生 whole 校验的参数类型为 i32）；业务整数列（尺寸、
/// 轴数、数量等）均在该范围内。外键列走关系下拉，不使用本校验。
fn build_int_validation(header: &str) -> Result<DataValidation, rust_xlsxwriter::XlsxError> {
    Ok(DataValidation::new()
        .allow_whole_number(DataValidationRule::Between(i32::MIN, i32::MAX))
        .set_input_title("整数")?
        .set_input_message(format!("「{header}」只能填写整数，不能包含文字、小数点或符号"))?
        .set_error_style(DataValidationErrorStyle::Stop)
        .set_error_title("输入类型错误")?
        .set_error_message(format!(
            "「{header}」必须是整数，不能输入文字、小数点或符号"
        ))?)
}
