use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminologyConfig {
    pub member_singular: String,
    pub member_plural: String,
    pub zone_singular: String,
    pub zone_plural: String,
    pub card_singular: String,
    pub card_plural: String,
    pub group_singular: String,
    pub group_plural: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CustomFieldType {
    Text,
    Number,
    Date,
    Boolean,
    Select,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomFieldDefinition {
    pub key: String,
    pub label: String,
    pub field_type: CustomFieldType,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, FromRow)]
pub struct AppSettingsRow {
    pub id: i64,
    pub org_name: String,
    pub logo_url: Option<String>,
    pub accent_color: String,
    pub terminology_json: String,
    pub custom_fields_json: String,
    pub anonymous_capacity_mode: i64,
    pub retention_days: i64,
    pub default_debounce_secs: i64,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub org_name: String,
    pub logo_url: Option<String>,
    pub accent_color: String,
    pub terminology: TerminologyConfig,
    pub custom_fields: Vec<CustomFieldDefinition>,
    pub anonymous_capacity_mode: bool,
    pub retention_days: i64,
    pub default_debounce_secs: i64,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicSettings {
    pub org_name: String,
    pub logo_url: Option<String>,
    pub accent_color: String,
    pub terminology: TerminologyConfig,
}

#[derive(Debug, Deserialize)]
pub struct UpdateSettingsRequest {
    pub org_name: String,
    pub logo_url: Option<String>,
    pub accent_color: String,
    pub terminology: TerminologyConfig,
    pub custom_fields: Vec<CustomFieldDefinition>,
    pub anonymous_capacity_mode: bool,
    pub retention_days: i64,
    pub default_debounce_secs: i64,
}
