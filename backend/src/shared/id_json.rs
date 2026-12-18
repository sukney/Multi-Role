//! ID 的 JSON 边界转换：数据库和业务逻辑继续使用 i64，响应序列化为字符串。
//!
//! 反序列化同时兼容字符串与数字，保证旧版调用方和分批发布期间仍然可用。

use serde::{Deserialize, Deserializer, Serializer};
use serde_json::Value;

pub fn serialize<S>(value: &i64, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_str(&value.to_string())
}

pub fn deserialize<'de, D>(deserializer: D) -> Result<i64, D::Error>
where
    D: Deserializer<'de>,
{
    parse_id(Value::deserialize(deserializer)?).map_err(serde::de::Error::custom)
}

fn parse_id(value: Value) -> Result<i64, String> {
    match value {
        Value::Number(number) => number
            .as_i64()
            .ok_or_else(|| "ID 必须是 i64 范围内的整数".to_string()),
        Value::String(value) => value
            .trim()
            .parse::<i64>()
            .map_err(|_| "ID 必须是 i64 范围内的整数字符串".to_string()),
        _ => Err("ID 必须是整数或整数字符串".to_string()),
    }
}

pub mod optional {
    use super::{parse_id, serialize as serialize_id};
    use serde::{Deserialize, Deserializer, Serializer};
    use serde_json::Value;

    pub fn serialize<S>(value: &Option<i64>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match value {
            Some(id) => serialize_id(id, serializer),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
    where
        D: Deserializer<'de>,
    {
        match Option::<Value>::deserialize(deserializer)? {
            None | Some(Value::Null) => Ok(None),
            // 前端未选择时常见空串（如业务单据的 scaleId），按「不设置」处理。
            Some(Value::String(text)) if text.trim().is_empty() => Ok(None),
            Some(value) => parse_id(value).map(Some).map_err(serde::de::Error::custom),
        }
    }
}

pub mod sequence {
    use super::parse_id;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use serde_json::Value;

    pub fn serialize<S>(value: &[i64], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let values = value.iter().map(ToString::to_string).collect::<Vec<_>>();
        values.serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Vec<i64>, D::Error>
    where
        D: Deserializer<'de>,
    {
        Vec::<Value>::deserialize(deserializer)?
            .into_iter()
            .map(parse_id)
            .collect::<Result<Vec<_>, _>>()
            .map_err(serde::de::Error::custom)
    }
}

/// 将内部 ID 数组转换为 JSON 审计快照中的字符串数组。
pub fn to_json_strings(ids: &[i64]) -> Vec<String> {
    ids.iter().map(ToString::to_string).collect()
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};
    use serde_json::json;

    const ID: i64 = 9_007_199_254_740_993;

    #[derive(Debug, Deserialize, Serialize)]
    struct Request {
        #[serde(with = "crate::shared::id_json::sequence")]
        ids: Vec<i64>,
        #[serde(default, with = "crate::shared::id_json::optional")]
        parent_id: Option<i64>,
    }

    #[derive(Debug, Deserialize, Serialize)]
    struct Response {
        #[serde(with = "crate::shared::id_json")]
        id: i64,
    }

    #[test]
    fn id_serializes_without_losing_precision() {
        assert_eq!(
            serde_json::to_value(Response { id: ID }).unwrap(),
            json!({"id": ID.to_string()})
        );
        assert_eq!(
            serde_json::to_value(Response { id: i64::MAX }).unwrap()["id"],
            json!(i64::MAX.to_string())
        );
    }

    #[test]
    fn request_accepts_string_and_legacy_number_ids() {
        let from_string: Request = serde_json::from_value(json!({
            "ids": [ID.to_string()],
            "parent_id": ID.to_string()
        }))
        .unwrap();
        let from_number: Request =
            serde_json::from_value(json!({"ids": [ID], "parent_id": ID})).unwrap();

        assert_eq!(from_string.ids, vec![ID]);
        assert_eq!(from_string.parent_id, Some(ID));
        assert_eq!(from_number.ids, vec![ID]);
        assert_eq!(from_number.parent_id, Some(ID));
    }

    #[test]
    fn request_rejects_fractional_out_of_range_and_null_array_ids() {
        for value in [
            json!(1.5),
            json!(i64::MAX.to_string().parse::<u64>().unwrap() + 1),
            json!(null),
        ] {
            let result: Result<Response, _> = serde_json::from_value(json!({"id": value}));
            assert!(result.is_err());
        }
        let result: Result<Request, _> =
            serde_json::from_value(json!({"ids": [null], "parent_id": null}));
        assert!(result.is_err());
        let result: Request =
            serde_json::from_value(json!({"ids": [], "parent_id": null})).unwrap();
        assert!(result.ids.is_empty());
        assert_eq!(result.parent_id, None);
    }

    #[test]
    fn real_api_views_serialize_ids_as_strings() {
        use crate::platform::modules::base::authorization::service::{MeView, RoleView};
        let role = RoleView {
            id: ID,
            name: "审核员".to_string(),
            code: "auditor".to_string(),
            description: String::new(),
            data_scope: crate::shared::data_scope::DataScope::All,
            enabled: true,
            org_ids: Vec::new(),
        };
        let role = serde_json::to_value(role).unwrap();
        assert_eq!(role["id"], json!(ID.to_string()));
        let profile = serde_json::to_value(MeView {
            id: ID,
            org_id: Some(ID),
            username: "alice".to_string(),
            email: None,
            phone: None,
            name: None,
            avatar: None,
            roles: vec!["审核员".to_string()],
            enabled: true,
        })
        .unwrap();
        assert_eq!(profile["org_id"], json!(ID.to_string()));
        assert_eq!(role["org_ids"], json!([]));
    }
}
