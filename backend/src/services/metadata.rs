use chrono::NaiveDate;
use serde_json::{Map, Value};

use crate::error::AppError;
use crate::models::settings::{CustomFieldDefinition, CustomFieldType};

pub fn validate_member_metadata(
    raw: &Value,
    schema: &[CustomFieldDefinition],
) -> Result<Value, AppError> {
    let obj = match raw {
        Value::Object(m) => m,
        Value::Null => {
            if schema.iter().any(|f| f.required) {
                let missing: Vec<String> = schema
                    .iter()
                    .filter(|f| f.required)
                    .map(|f| format!("Custom field '{}' is required", f.label))
                    .collect();
                return Err(AppError::Validation(missing));
            }
            return Ok(Value::Object(Map::new()));
        }
        _ => {
            return Err(AppError::BadRequest(
                "metadata must be a JSON object".to_string(),
            ))
        }
    };

    let mut errors = Vec::new();
    let mut sanitized = Map::new();

    for key in obj.keys() {
        if !schema.iter().any(|f| &f.key == key) {
            errors.push(format!("Unknown custom field '{key}'"));
        }
    }

    for field in schema {
        let val_opt = obj.get(&field.key);
        let is_missing = match val_opt {
            None | Some(Value::Null) => true,
            Some(Value::String(s)) => s.trim().is_empty(),
            _ => false,
        };

        if is_missing {
            if field.required {
                errors.push(format!("Custom field '{}' is required", field.label));
            }
            continue;
        }

        let Some(val) = val_opt else {
            continue;
        };

        match field.field_type {
            CustomFieldType::Text => match val.as_str() {
                Some(s) => {
                    let trimmed = s.trim();
                    if trimmed.len() > 500 {
                        errors.push(format!(
                            "Custom field '{}' exceeds 500 characters",
                            field.label
                        ));
                    } else {
                        sanitized.insert(field.key.clone(), Value::String(trimmed.to_string()));
                    }
                }
                None => errors.push(format!("Custom field '{}' must be text", field.label)),
            },
            CustomFieldType::Number => match val.as_f64() {
                Some(n) if n.is_finite() => {
                    sanitized.insert(field.key.clone(), val.clone());
                }
                _ => errors.push(format!("Custom field '{}' must be a number", field.label)),
            },
            CustomFieldType::Date => match val.as_str() {
                Some(s) => {
                    let trimmed = s.trim();
                    if NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").is_err() {
                        errors.push(format!(
                            "Custom field '{}' must be a YYYY-MM-DD date",
                            field.label
                        ));
                    } else {
                        sanitized.insert(field.key.clone(), Value::String(trimmed.to_string()));
                    }
                }
                None => errors.push(format!(
                    "Custom field '{}' must be a YYYY-MM-DD date string",
                    field.label
                )),
            },
            CustomFieldType::Boolean => match val.as_bool() {
                Some(b) => {
                    sanitized.insert(field.key.clone(), Value::Bool(b));
                }
                None => errors.push(format!("Custom field '{}' must be a boolean", field.label)),
            },
            CustomFieldType::Select => match val.as_str() {
                Some(s) => {
                    let trimmed = s.trim();
                    if !field.options.iter().any(|opt| opt == trimmed) {
                        errors.push(format!(
                            "Custom field '{}' value '{}' is not in allowed options",
                            field.label, trimmed
                        ));
                    } else {
                        sanitized.insert(field.key.clone(), Value::String(trimmed.to_string()));
                    }
                }
                None => errors.push(format!(
                    "Custom field '{}' must be a string option",
                    field.label
                )),
            },
        }
    }

    if !errors.is_empty() {
        return Err(AppError::Validation(errors));
    }

    Ok(Value::Object(sanitized))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_schema() -> Vec<CustomFieldDefinition> {
        vec![
            CustomFieldDefinition {
                key: "department".to_string(),
                label: "Department".to_string(),
                field_type: CustomFieldType::Select,
                required: true,
                options: vec!["Engineering".to_string(), "Operations".to_string()],
            },
            CustomFieldDefinition {
                key: "expiry_date".to_string(),
                label: "Expiry Date".to_string(),
                field_type: CustomFieldType::Date,
                required: false,
                options: vec![],
            },
            CustomFieldDefinition {
                key: "credits".to_string(),
                label: "Credits".to_string(),
                field_type: CustomFieldType::Number,
                required: false,
                options: vec![],
            },
            CustomFieldDefinition {
                key: "safety_trained".to_string(),
                label: "Safety Trained".to_string(),
                field_type: CustomFieldType::Boolean,
                required: false,
                options: vec![],
            },
        ]
    }

    #[test]
    fn validates_good_metadata() {
        let schema = sample_schema();
        let val = json!({
            "department": "Engineering",
            "expiry_date": "2027-01-15",
            "credits": 42,
            "safety_trained": true
        });
        let res = validate_member_metadata(&val, &schema).expect("valid metadata");
        assert_eq!(res["department"], "Engineering");
        assert_eq!(res["safety_trained"], true);
    }

    #[test]
    fn rejects_missing_required_and_bad_select() {
        let schema = sample_schema();
        assert!(validate_member_metadata(&json!({}), &schema).is_err());
        assert!(validate_member_metadata(
            &json!({ "department": "Unknown", "expiry_date": "bad-date" }),
            &schema
        )
        .is_err());
        assert!(validate_member_metadata(
            &json!({ "department": "Engineering", "extra": "x" }),
            &schema
        )
        .is_err());
    }
}
