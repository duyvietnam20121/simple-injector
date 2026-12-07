//! Flag values: JSON <-> text <-> 32-bit integer.

use serde_json::Value;

/// Text form of a JSON value that can be a flag value (string, bool or number).
/// Anything else (null, array, object) is not a valid flag value.
pub fn json_value_to_string(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                return Some(integer.to_string());
            }
            if let Some(integer) = number.as_u64() {
                return Some(integer.to_string());
            }
            let float = number.as_f64()?;
            if float.fract() == 0.0 && float.abs() < 1e15 {
                Some(format!("{}", float as i64))
            } else {
                Some(format!("{float}"))
            }
        }
        _ => None,
    }
}

/// Parses `true` / `false` (case-insensitive), decimal or `0x` hexadecimal into an i32.
pub fn parse_int32_value(text: &str) -> Option<i32> {
    let normalized = text.trim().to_lowercase();
    match normalized.as_str() {
        "true" => return Some(1),
        "false" => return Some(0),
        _ => {}
    }
    let parsed = match normalized.strip_prefix("0x") {
        Some(hex) => i64::from_str_radix(hex, 16).ok()?,
        None => normalized.parse::<i64>().ok()?,
    };
    i32::try_from(parsed).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn converts_json_values() {
        assert_eq!(json_value_to_string(&json!("abc")).as_deref(), Some("abc"));
        assert_eq!(json_value_to_string(&json!(true)).as_deref(), Some("true"));
        assert_eq!(json_value_to_string(&json!(false)).as_deref(), Some("false"));
        assert_eq!(json_value_to_string(&json!(120)).as_deref(), Some("120"));
        assert_eq!(json_value_to_string(&json!(-7)).as_deref(), Some("-7"));
        assert_eq!(json_value_to_string(&json!(2.0)).as_deref(), Some("2"));
        assert_eq!(json_value_to_string(&json!(0.5)).as_deref(), Some("0.5"));
        assert_eq!(json_value_to_string(&json!(null)), None);
        assert_eq!(json_value_to_string(&json!([1])), None);
        assert_eq!(json_value_to_string(&json!({"a": 1})), None);
    }

    #[test]
    fn parses_bools_ints_and_hex() {
        assert_eq!(parse_int32_value("true"), Some(1));
        assert_eq!(parse_int32_value(" FALSE "), Some(0));
        assert_eq!(parse_int32_value("120"), Some(120));
        assert_eq!(parse_int32_value("-5"), Some(-5));
        assert_eq!(parse_int32_value("0x10"), Some(16));
        assert_eq!(parse_int32_value("0XfF"), Some(255));
    }

    #[test]
    fn rejects_bad_and_out_of_range_values() {
        assert_eq!(parse_int32_value(""), None);
        assert_eq!(parse_int32_value("abc"), None);
        assert_eq!(parse_int32_value("1.5"), None);
        assert_eq!(parse_int32_value("0x"), None);
        assert_eq!(parse_int32_value("2147483648"), None);
        assert_eq!(parse_int32_value("-2147483649"), None);
        assert_eq!(parse_int32_value("2147483647"), Some(i32::MAX));
        assert_eq!(parse_int32_value("-2147483648"), Some(i32::MIN));
    }
}
