//! 插件用户配置：按 `meta.config` 的 JSON Schema 常用关键字校验、降级并读写 `config/<插件标识>.json`。

use cogx_fs as fs;
use std::path::Path;
use std::path::PathBuf;

use regex::Regex;
use serde_json::Map;
use serde_json::Value;

use crate::contract::PluginConfig;
use crate::contract::PluginId;
use crate::error::CogxError;
use crate::file::json_pretty_bytes;
use crate::file::write_atomic;
use crate::workspace::COGX_DIR_NAME;

/// 计算插件配置文件路径 `.cogx/config/<plugin_id>.json`。
pub fn config_file_path(workspace_root: &Path, plugin_id: &PluginId) -> PathBuf {
    workspace_root
        .join(COGX_DIR_NAME)
        .join("config")
        .join(format!("{}.json", plugin_id.as_str()))
}

/// 读取配置文件原始 JSON；缺失、损坏或非对象一律返回空对象。
pub fn read_config_file(workspace_root: &Path, plugin_id: &PluginId) -> Value {
    let path = config_file_path(workspace_root, plugin_id);
    let Ok(raw) = fs::read(&path) else {
        return Value::Object(Map::new());
    };
    match serde_json::from_slice::<Value>(&raw) {
        Ok(value) if value.is_object() => value,
        _ => Value::Object(Map::new()),
    }
}

/// 解析当前生效配置：只保留 schema 声明过的键，按“合法存储值 → 默认值 → null”降级。
pub fn resolve_config(schema: &Value, stored: &Value) -> PluginConfig {
    let mut output = Map::new();
    let Some(definitions) = schema.as_object() else {
        return PluginConfig(std::collections::BTreeMap::new());
    };
    let stored_object = stored.as_object();
    for (key, definition) in definitions {
        if !definition.is_object() {
            continue;
        }
        let stored_value = stored_object.and_then(|object| object.get(key));
        let value = match stored_value {
            Some(candidate) if validate_value(definition, candidate) => candidate.clone(),
            _ => default_value(definition),
        };
        output.insert(key.clone(), value);
    }
    PluginConfig(output.into_iter().collect())
}

/// 读取并校验工作区当前配置，供插件引导数据与控制中心读取。
pub fn effective_config(
    workspace_root: &Path,
    plugin_id: &PluginId,
    schema: &Value,
) -> PluginConfig {
    let stored = read_config_file(workspace_root, plugin_id);
    resolve_config(schema, &stored)
}

/// 原子写回插件配置；写入前先按 schema 归一化，返回落盘的生效值。
pub fn save_config(
    workspace_root: &Path,
    plugin_id: &PluginId,
    schema: &Value,
    values: &PluginConfig,
) -> anyhow::Result<PluginConfig> {
    let stored = serde_json::to_value(values).map_err(|error| {
        CogxError::internal(format!("failed to serialize plugin config: {error}"))
    })?;
    let normalized = resolve_config(schema, &stored);
    let payload = serde_json::to_value(&normalized).map_err(|error| {
        CogxError::internal(format!("failed to serialize plugin config: {error}"))
    })?;
    let bytes = json_pretty_bytes(&payload)?;
    let path = config_file_path(workspace_root, plugin_id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            CogxError::internal(format!(
                "failed to create plugin config directory {}: {error}",
                parent.display()
            ))
        })?;
    }
    write_atomic(&path, &bytes)?;
    Ok(normalized)
}

/// 计算字段的默认值：`default` 不合法或缺失时回落 null，绝不把脏值交给插件。
fn default_value(definition: &Value) -> Value {
    match definition.get("default") {
        Some(candidate) if validate_value(definition, candidate) => candidate.clone(),
        _ => Value::Null,
    }
}

/// 校验单个配置值是否满足字段定义；不认识的关键字忽略，非法约束不阻断。
pub fn validate_value(definition: &Value, value: &Value) -> bool {
    let Some(object) = definition.as_object() else {
        return false;
    };
    let field_type = object.get("type").and_then(Value::as_str);
    match field_type {
        Some("string") => {
            let Some(text) = value.as_str() else {
                return false;
            };
            let length = text.chars().count() as u64;
            if let Some(minimum) = object.get("minLength").and_then(Value::as_u64)
                && length < minimum
            {
                return false;
            }
            if let Some(maximum) = object.get("maxLength").and_then(Value::as_u64)
                && length > maximum
            {
                return false;
            }
            if let Some(pattern) = object.get("pattern").and_then(Value::as_str)
                && let Ok(regex) = Regex::new(pattern)
                && !regex.is_match(text)
            {
                return false;
            }
        }
        Some("number") => {
            let Some(number) = value.as_f64() else {
                return false;
            };
            if !check_range(object, number) {
                return false;
            }
        }
        Some("integer") => {
            let Some(number) = value.as_f64() else {
                return false;
            };
            if number.fract() != 0.0 {
                return false;
            }
            if !check_range(object, number) {
                return false;
            }
        }
        Some("boolean") => {
            if !value.is_boolean() {
                return false;
            }
        }
        Some("array") => {
            let Some(items) = value.as_array() else {
                return false;
            };
            let Some(item_definition) = object.get("items") else {
                return false;
            };
            let Some(item_object) = item_definition.as_object() else {
                return false;
            };
            let item_type = item_object.get("type").and_then(Value::as_str);
            if !matches!(
                item_type,
                Some("string") | Some("number") | Some("integer") | Some("boolean")
            ) {
                return false;
            }
            if let Some(minimum) = object.get("minItems").and_then(Value::as_u64)
                && (items.len() as u64) < minimum
            {
                return false;
            }
            if let Some(maximum) = object.get("maxItems").and_then(Value::as_u64)
                && (items.len() as u64) > maximum
            {
                return false;
            }
            for item in items {
                if !validate_value(item_definition, item) {
                    return false;
                }
            }
        }
        Some(_) => return false,
        None => {
            if matches!(value, Value::Null) {
                return false;
            }
        }
    }
    if let Some(options) = object.get("enum").and_then(Value::as_array)
        && !options.iter().any(|option| option == value)
    {
        return false;
    }
    true
}

// 校验数值字段的 minimum / maximum 范围。
fn check_range(object: &Map<String, Value>, number: f64) -> bool {
    if let Some(minimum) = object.get("minimum").and_then(Value::as_f64)
        && number < minimum
    {
        return false;
    }
    if let Some(maximum) = object.get("maximum").and_then(Value::as_f64)
        && number > maximum
    {
        return false;
    }
    true
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::effective_config;
    use super::read_config_file;
    use super::resolve_config;
    use super::save_config;
    use crate::contract::PluginConfig;
    use crate::contract::PluginId;
    use crate::test_support::create_temp_root;
    use cogx_fs as fs;
    use serde_json::json;
    use std::collections::BTreeMap;

    fn sample_schema() -> serde_json::Value {
        json!({
            "workMinutes": {
                "type": "integer",
                "title": "专注时长",
                "default": 25,
                "minimum": 1,
                "maximum": 120
            },
            "enableSound": { "type": "boolean", "default": true },
            "label": {
                "type": "string",
                "default": "专注",
                "minLength": 1,
                "maxLength": 10,
                "pattern": "^[\\p{Han}a-zA-Z]+$"
            },
            "mode": { "type": "string", "enum": ["a", "b"], "default": "a" },
            "noDefault": { "type": "number" }
        })
    }

    // 覆盖：存储值合法时保留，非法类型/越界/枚举外/缺失统一下降到默认值或 null，未声明键被丢弃。
    #[test]
    fn resolves_config_with_fallback_and_drops_undeclared() -> anyhow::Result<()> {
        let schema = sample_schema();
        let stored = json!({
            "workMinutes": 50,
            "enableSound": "yes",
            "label": "番茄focus",
            "mode": "c",
            "noDefault": 3.5,
            "undeclared": 1
        });
        let config = resolve_config(&schema, &stored);
        assert_eq!(config.0.get("workMinutes"), Some(&json!(50)));
        assert_eq!(config.0.get("enableSound"), Some(&json!(true)));
        assert_eq!(config.0.get("label"), Some(&json!("番茄focus")));
        assert_eq!(config.0.get("mode"), Some(&json!("a")));
        assert_eq!(config.0.get("noDefault"), Some(&json!(3.5)));
        assert_eq!(config.0.get("undeclared"), None);

        let invalid = json!({ "workMinutes": 999, "label": "", "mode": "b" });
        let config = resolve_config(&schema, &invalid);
        assert_eq!(config.0.get("workMinutes"), Some(&json!(25)));
        assert_eq!(config.0.get("label"), Some(&json!("专注")));
        assert_eq!(config.0.get("mode"), Some(&json!("b")));
        Ok(())
    }

    // 覆盖：数组字段校验元素类型、items.enum 多选与数组长度边界，非法值回落 null 或默认值。
    #[test]
    fn validates_array_fields() -> anyhow::Result<()> {
        let schema = json!({
            "tags": {
                "type": "array",
                "items": { "type": "string", "enum": ["work", "study"] },
                "default": []
            },
            "shortcuts": {
                "type": "array",
                "items": { "type": "string", "minLength": 1 },
                "minItems": 1,
                "maxItems": 2,
                "default": ["a"]
            },
            "scores": {
                "type": "array",
                "items": { "type": "integer", "minimum": 0 },
                "default": null
            }
        });
        let valid = json!({
            "tags": ["work", "study"],
            "shortcuts": ["a", "b"],
            "scores": [0, 10]
        });
        let resolved = resolve_config(&schema, &valid);
        assert_eq!(resolved.0.get("tags"), Some(&json!(["work", "study"])));
        assert_eq!(resolved.0.get("shortcuts"), Some(&json!(["a", "b"])));
        assert_eq!(resolved.0.get("scores"), Some(&json!([0, 10])));

        let invalid = json!({
            "tags": ["unknown"],
            "shortcuts": ["a", "b", "c"],
            "scores": [-1]
        });
        let resolved = resolve_config(&schema, &invalid);
        assert_eq!(resolved.0.get("tags"), Some(&json!([])));
        assert_eq!(resolved.0.get("shortcuts"), Some(&json!(["a"])));
        assert_eq!(resolved.0.get("scores"), Some(&json!(null)));
        Ok(())
    }

    // 覆盖：缺失或损坏的配置文件按空配置处理，保存时归一化并原子写盘。
    #[test]
    fn reads_and_saves_config_file() -> anyhow::Result<()> {
        let root = create_temp_root("plugin-config")?;
        let plugin_id = PluginId::parse("local.demo")?;
        assert_eq!(read_config_file(&root, &plugin_id), json!({}));

        let schema = sample_schema();
        let mut values = BTreeMap::new();
        values.insert("workMinutes".to_string(), json!(30));
        values.insert("enableSound".to_string(), json!("bad"));
        values.insert("extra".to_string(), json!(1));
        let saved = save_config(&root, &plugin_id, &schema, &PluginConfig(values))?;
        assert_eq!(saved.0.get("workMinutes"), Some(&json!(30)));
        assert_eq!(saved.0.get("enableSound"), Some(&json!(true)));
        assert_eq!(saved.0.get("extra"), None);

        let effective = effective_config(&root, &plugin_id, &schema);
        assert_eq!(effective, saved);
        fs::write(root.join(".cogx/config/local.demo.json"), "{broken")?;
        assert_eq!(read_config_file(&root, &plugin_id), json!({}));
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
