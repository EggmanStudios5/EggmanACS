export type UserRole = "admin" | "operator" | "kiosk";
export type MemberStatus = "active" | "suspended";
export type ZoneMode = "occupancy" | "attendance" | "access_control";
export type TrafficLight = "green" | "yellow" | "red";
export type DeviceRole = "in" | "out" | "toggle" | "door";
export type DeviceStatus = "active" | "revoked";
export type CustomFieldType = "text" | "number" | "date" | "boolean" | "select";

export interface ApiErrorEnvelope {
  error: {
    code: string;
    message: string;
    details?: string[];
  };
}

export interface UserPublic {
  id: string;
  username: string;
  display_name: string;
  role: UserRole;
  is_active: boolean;
  created_at: string;
  updated_at: string;
  last_login_at: string | null;
}

export interface AuthStatusResponse {
  setup_required: boolean;
  authenticated: boolean;
  user: UserPublic | null;
}

export interface AuthUserResponse {
  user: UserPublic;
}

export interface TerminologyConfig {
  member_singular: string;
  member_plural: string;
  zone_singular: string;
  zone_plural: string;
  card_singular: string;
  card_plural: string;
  group_singular: string;
  group_plural: string;
}

export interface CustomFieldDefinition {
  key: string;
  label: string;
  field_type: CustomFieldType;
  required: boolean;
  options: string[];
}

export interface PublicSettings {
  org_name: string;
  logo_url: string | null;
  accent_color: string;
  terminology: TerminologyConfig;
}

export interface AppSettings extends PublicSettings {
  custom_fields: CustomFieldDefinition[];
  anonymous_capacity_mode: boolean;
  retention_days: number;
  default_debounce_secs: number;
  updated_at: string;
}

export interface UpdateSettingsRequest {
  org_name: string;
  logo_url: string | null;
  accent_color: string;
  terminology: TerminologyConfig;
  custom_fields: CustomFieldDefinition[];
  anonymous_capacity_mode: boolean;
  retention_days: number;
  default_debounce_secs: number;
}

export interface GroupPublic {
  id: string;
  name: string;
  description: string | null;
  member_count: number;
  created_at: string;
  updated_at: string;
}

export interface GroupSummary {
  id: string;
  name: string;
}

export interface CardPublic {
  id: string;
  member_id: string;
  uid_masked: string;
  label: string | null;
  is_active: boolean;
  expires_at: string | null;
  created_at: string;
  updated_at: string;
}

export type MetadataValue = string | number | boolean | null;

export interface MemberPublic {
  id: string;
  external_id: string | null;
  full_name: string;
  email: string | null;
  status: MemberStatus;
  metadata: Record<string, MetadataValue>;
  groups: GroupSummary[];
  cards: CardPublic[];
  created_at: string;
  updated_at: string;
}

export interface MemberListResponse {
  items: MemberPublic[];
  total: number;
}

export interface CreateMemberRequest {
  external_id: string | null;
  full_name: string;
  email: string | null;
  status: MemberStatus;
  metadata: Record<string, MetadataValue>;
  group_ids: string[];
}

export interface UpdateMemberRequest {
  external_id?: string | null;
  full_name?: string;
  email?: string | null;
  status?: MemberStatus;
  metadata?: Record<string, MetadataValue>;
  group_ids?: string[];
}

export interface CsvImportRowError {
  row: number;
  message: string;
}

export interface CsvImportResponse {
  created: number;
  updated: number;
  cards_enrolled: number;
  errors: CsvImportRowError[];
}

export interface ZonePublic {
  id: string;
  name: string;
  description: string | null;
  mode: ZoneMode;
  max_capacity: number | null;
  warn_threshold_pct: number;
  full_threshold_pct: number;
  manual_offset: number;
  current_occupancy: number;
  traffic_light: TrafficLight;
  device_count: number;
  kiosk_token: string;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface ZonePresentMember {
  member_id: string | null;
  full_name: string | null;
  entered_at: string;
  device_id: string | null;
}

export interface ZoneAccessRulePublic {
  id: string;
  zone_id: string;
  group_id: string;
  group_name: string;
  days_of_week: string;
  start_time: string;
  end_time: string;
  timezone: string;
  is_active: boolean;
  created_at: string;
}

export interface ZoneDetailResponse {
  zone: ZonePublic;
  present_members: ZonePresentMember[];
  rules: ZoneAccessRulePublic[];
  anonymous_mode: boolean;
}

export interface KioskZoneView {
  zone_id: string;
  zone_name: string;
  mode: ZoneMode;
  current_occupancy: number;
  max_capacity: number | null;
  warn_threshold_pct: number;
  full_threshold_pct: number;
  status: TrafficLight;
  org_name: string;
  logo_url: string | null;
  accent_color: string;
  zone_label: string;
  updated_at: string;
}

export interface DevicePublic {
  id: string;
  name: string;
  zone_id: string | null;
  role: DeviceRole;
  token_prefix: string;
  status: DeviceStatus;
  firmware_version: string | null;
  ip_address: string | null;
  last_seen_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface ProvisionedDeviceResponse {
  device: DevicePublic;
  device_token: string;
}

export interface EnrollModeResponse {
  device_id: string;
  active: boolean;
  expires_at: string;
}

export interface DeviceCommandOut {
  id: string;
  command_type: string;
  payload: Record<string, unknown>;
  created_at: string;
}

export interface ScanLogEntry {
  id: string;
  zone_id: string | null;
  zone_name: string | null;
  device_id: string | null;
  device_name: string | null;
  member_id: string | null;
  member_name: string | null;
  uid_hash_short: string;
  action: string;
  result: string;
  reason: string | null;
  is_offline_sync: boolean;
  scanned_at: string;
  created_at: string;
}

export interface ScanLogListResponse {
  items: ScanLogEntry[];
  total: number;
}

export interface AttendanceSessionEntry {
  id: string;
  zone_id: string;
  zone_name: string;
  member_id: string | null;
  member_name: string | null;
  work_date: string;
  clock_in_at: string;
  clock_out_at: string | null;
  duration_seconds: number | null;
}

export interface AttendanceDailySummary {
  work_date: string;
  zone_id: string;
  zone_name: string;
  member_id: string | null;
  member_name: string | null;
  total_seconds: number;
  total_hours: number;
  sessions_count: number;
}

export interface AttendanceReportResponse {
  sessions: AttendanceSessionEntry[];
  daily_summaries: AttendanceDailySummary[];
}

export interface WebhookPublic {
  id: string;
  name: string;
  url: string;
  secret_masked: string;
  events: string[];
  is_active: boolean;
  last_status_code: number | null;
  last_triggered_at: string | null;
  last_error: string | null;
  created_at: string;
  updated_at: string;
}

export interface CreatedWebhookResponse {
  webhook: WebhookPublic;
  secret: string;
}

export interface WebhookDeliveryResult {
  webhook_id: string;
  status_code: number | null;
  error: string | null;
}

export interface AuditLogEntry {
  id: string;
  actor_user_id: string | null;
  actor_username: string;
  action: string;
  target_type: string;
  target_id: string | null;
  details: Record<string, unknown>;
  ip_address: string | null;
  created_at: string;
}

export interface AuditListResponse {
  items: AuditLogEntry[];
  total: number;
}

export interface RetentionCleanupResult {
  retention_days: number;
  deleted_scan_logs: number;
  deleted_attendance_sessions: number;
  expired_commands: number;
}

// WebSocket events
export interface ZoneOccupancyPayload {
  zone_id: string;
  zone_name: string;
  current_occupancy: number;
  max_capacity: number | null;
  status: TrafficLight;
  updated_at: string;
}

export interface ScanBroadcastPayload {
  id: string;
  zone_id: string | null;
  zone_name: string | null;
  device_id: string;
  device_name: string;
  member_id: string | null;
  member_name: string | null;
  uid_masked: string | null;
  action: string;
  result: string;
  reason: string | null;
  scanned_at: string;
}

export interface EnrollmentCapturePayload {
  device_id: string;
  uid: string;
  uid_masked: string;
  captured_at: string;
}

export interface DeviceStatusPayload {
  device_id: string;
  device_name: string;
  online: boolean;
  last_seen_at: string | null;
}

export type WsEvent =
  | { type: "zone_occupancy_changed"; data: ZoneOccupancyPayload }
  | { type: "scan_event"; data: ScanBroadcastPayload }
  | { type: "enrollment_captured"; data: EnrollmentCapturePayload }
  | { type: "device_status_changed"; data: DeviceStatusPayload };
