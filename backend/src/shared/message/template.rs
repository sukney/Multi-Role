//! 消息模板占位符渲染。
//!
//! 契约约定：使用 `{变量名}` 单花括号；命中变量则替换为字符串值，
//! 未知变量（或变量值为 null）**保留原样**，渲染失败不阻塞投递。

use serde_json::Value;

/// 提取模板中的全部占位符名称（去重、保持出现顺序）。
///
/// 供模板编辑端变量提示 / 校验复用；当前后端渲染走 [`render`]，此处保留公开工具。
#[allow(dead_code)]
pub fn extract_placeholders(template: &str) -> Vec<String> {
    let mut names = Vec::new();
    let chars: Vec<char> = template.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] != '{' {
            index += 1;
            continue;
        }
        // 转义的 `{{` 视为普通左花括号，不参与占位符。
        if index + 1 < chars.len() && chars[index + 1] == '{' {
            index += 2;
            continue;
        }
        let start = index + 1;
        let mut end = start;
        while end < chars.len() && chars[end] != '}' {
            end += 1;
        }
        if end < chars.len() {
            let name: String = chars[start..end].iter().collect();
            let trimmed = name.trim();
            if !trimmed.is_empty()
                && trimmed
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
                && !names.iter().any(|existing| existing == trimmed)
            {
                names.push(trimmed.to_string());
            }
            index = end + 1;
        } else {
            index = chars.len();
        }
    }
    names
}

/// 渲染单个模板字符串。未知 / 缺失变量保留原始 `{name}` 文本。
pub fn render(template: &str, variables: &Value) -> String {
    let mut output = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        output.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        // 转义 `{{`：原样输出一个 `{`，继续处理后续。
        if after_open.starts_with('{') {
            output.push('{');
            rest = &after_open[1..];
            continue;
        }
        let Some(close_rel) = after_open.find('}') else {
            // 没有闭合花括号，剩余内容原样保留。
            output.push_str(&rest[open..]);
            rest = "";
            break;
        };
        let name = &after_open[..close_rel];
        let trimmed = name.trim();
        let valid = !trimmed.is_empty()
            && trimmed
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
        let replacement = if valid {
            lookup(variables, trimmed).and_then(value_to_string)
        } else {
            None
        };
        match replacement {
            Some(value) => output.push_str(&value),
            None => output.push_str(&rest[open..open + 1 + close_rel + 1]),
        }
        rest = &after_open[close_rel + 1..];
    }
    output.push_str(rest);
    output
}

/// 同时渲染标题与正文。
pub fn render_pair(title: &str, content: &str, variables: &Value) -> (String, String) {
    (render(title, variables), render(content, variables))
}

/// 支持点分路径读取嵌套变量，如 `user.name`。
fn lookup<'a>(variables: &'a Value, name: &str) -> Option<&'a Value> {
    let mut current = variables;
    for part in name.split('.') {
        current = current.get(part)?;
    }
    Some(current)
}

fn value_to_string(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Number(number) => Some(number.to_string()),
        Value::Object(_) | Value::Array(_) => Some(value.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn replaces_known_placeholders() {
        let vars = json!({"name": "张三", "level": "critical"});
        assert_eq!(render("你好 {name}", &vars), "你好 张三");
        assert_eq!(render("{level} 告警", &vars), "critical 告警");
    }

    #[test]
    fn unknown_placeholder_is_preserved() {
        let vars = json!({"name": "张三"});
        assert_eq!(
            render("你好 {name}，{missing} 请查收", &vars),
            "你好 张三，{missing} 请查收"
        );
    }

    #[test]
    fn missing_variable_keeps_original_braces() {
        let vars = json!({});
        assert_eq!(render("金额 {amount} 元", &vars), "金额 {amount} 元");
    }

    #[test]
    fn nested_dotted_placeholder_resolves() {
        let vars = json!({"user": {"name": "李四"}});
        assert_eq!(render("欢迎 {user.name}", &vars), "欢迎 李四");
    }

    #[test]
    fn extract_placeholders_dedup_and_order() {
        let names = extract_placeholders("{a} {b} {a} {c}");
        assert_eq!(names, vec!["a", "b", "c"]);
    }

    #[test]
    fn render_pair_renders_both() {
        let vars = json!({"title": "公告", "body": "正文"});
        let (title, content) = render_pair("{title}", "{body}", &vars);
        assert_eq!(title, "公告");
        assert_eq!(content, "正文");
    }
}
