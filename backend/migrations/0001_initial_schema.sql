-- Eggman Access Initial SQLite Schema
PRAGMA foreign_keys = ON;

-- 1. Singleton configuration & white-label settings
CREATE TABLE IF NOT EXISTS app_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    org_name TEXT NOT NULL DEFAULT 'Eggman Access',
    logo_url TEXT,
    accent_color TEXT NOT NULL DEFAULT '#2563eb',
    terminology_json TEXT NOT NULL DEFAULT '{"member_singular":"Member","member_plural":"Members","zone_singular":"Zone","zone_plural":"Zones","card_singular":"Card","card_plural":"Cards","group_singular":"Group","group_plural":"Groups"}',
    custom_fields_json TEXT NOT NULL DEFAULT '[]',
    anonymous_capacity_mode INTEGER NOT NULL DEFAULT 0 CHECK (anonymous_capacity_mode IN (0, 1)),
    retention_days INTEGER NOT NULL DEFAULT 90 CHECK (retention_days >= 0),
    default_debounce_secs INTEGER NOT NULL DEFAULT 3 CHECK (default_debounce_secs >= 0 AND default_debounce_secs <= 300),
    updated_at TEXT NOT NULL
);

INSERT OR IGNORE INTO app_settings (
    id,
    org_name,
    logo_url,
    accent_color,
    terminology_json,
    custom_fields_json,
    anonymous_capacity_mode,
    retention_days,
    default_debounce_secs,
    updated_at
) VALUES (
    1,
    'Eggman Access',
    NULL,
    '#2563eb',
    '{"member_singular":"Member","member_plural":"Members","zone_singular":"Zone","zone_plural":"Zones","card_singular":"Card","card_plural":"Cards","group_singular":"Group","group_plural":"Groups"}',
    '[]',
    0,
    90,
    3,
    strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
);

-- 2. Web / system RBAC users
CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY,
    username TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin', 'operator', 'kiosk')),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    last_login_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_users_role_active ON users(role, is_active);

-- 3. Permission / organizational groups
CREATE TABLE IF NOT EXISTS groups (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    description TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- 4. People / cardholders (generic, modular via metadata_json)
CREATE TABLE IF NOT EXISTS members (
    id TEXT PRIMARY KEY,
    external_id TEXT UNIQUE,
    full_name TEXT NOT NULL,
    email TEXT,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'suspended')),
    metadata_json TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_members_status ON members(status);
CREATE INDEX IF NOT EXISTS idx_members_full_name ON members(full_name);

-- 5. Member <-> Group many-to-many
CREATE TABLE IF NOT EXISTS member_groups (
    member_id TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
    group_id TEXT NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
    PRIMARY KEY (member_id, group_id)
);

CREATE INDEX IF NOT EXISTS idx_member_groups_group_id ON member_groups(group_id);

-- 6. RFID/NFC Cards (no raw UID stored; HMAC-SHA256 hashes + masked display)
CREATE TABLE IF NOT EXISTS cards (
    id TEXT PRIMARY KEY,
    member_id TEXT NOT NULL REFERENCES members(id) ON DELETE CASCADE,
    uid_hash TEXT NOT NULL UNIQUE,
    offline_hash TEXT NOT NULL,
    uid_masked TEXT NOT NULL,
    label TEXT,
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    expires_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_cards_member_id ON cards(member_id);
CREATE INDEX IF NOT EXISTS idx_cards_uid_hash ON cards(uid_hash);
CREATE INDEX IF NOT EXISTS idx_cards_offline_hash ON cards(offline_hash);

-- 7. Zones (occupancy, attendance, or access_control)
CREATE TABLE IF NOT EXISTS zones (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    description TEXT,
    mode TEXT NOT NULL CHECK (mode IN ('occupancy', 'attendance', 'access_control')),
    max_capacity INTEGER CHECK (max_capacity IS NULL OR max_capacity >= 0),
    warn_threshold_pct INTEGER NOT NULL DEFAULT 75 CHECK (warn_threshold_pct >= 0 AND warn_threshold_pct <= 100),
    full_threshold_pct INTEGER NOT NULL DEFAULT 95 CHECK (full_threshold_pct >= 0 AND full_threshold_pct <= 100),
    manual_offset INTEGER NOT NULL DEFAULT 0,
    kiosk_token TEXT NOT NULL UNIQUE,
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- 8. Access rules (group + day/time windows per zone)
CREATE TABLE IF NOT EXISTS zone_access_rules (
    id TEXT PRIMARY KEY,
    zone_id TEXT NOT NULL REFERENCES zones(id) ON DELETE CASCADE,
    group_id TEXT NOT NULL REFERENCES groups(id) ON DELETE CASCADE,
    days_of_week TEXT NOT NULL DEFAULT '1,2,3,4,5,6,7',
    start_time TEXT NOT NULL DEFAULT '00:00',
    end_time TEXT NOT NULL DEFAULT '23:59',
    timezone TEXT NOT NULL DEFAULT 'UTC',
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_zone_access_rules_zone_group ON zone_access_rules(zone_id, group_id);

-- 9. Active occupancy presence per zone
CREATE TABLE IF NOT EXISTS zone_presence (
    zone_id TEXT NOT NULL REFERENCES zones(id) ON DELETE CASCADE,
    uid_hash TEXT NOT NULL,
    member_id TEXT REFERENCES members(id) ON DELETE SET NULL,
    entered_at TEXT NOT NULL,
    device_id TEXT,
    PRIMARY KEY (zone_id, uid_hash)
);

CREATE INDEX IF NOT EXISTS idx_zone_presence_member_id ON zone_presence(member_id);

-- 10. Attendance sessions
CREATE TABLE IF NOT EXISTS attendance_sessions (
    id TEXT PRIMARY KEY,
    zone_id TEXT NOT NULL REFERENCES zones(id) ON DELETE CASCADE,
    member_id TEXT REFERENCES members(id) ON DELETE SET NULL,
    uid_hash TEXT NOT NULL,
    clock_in_at TEXT NOT NULL,
    clock_out_at TEXT,
    duration_seconds INTEGER,
    in_device_id TEXT,
    out_device_id TEXT,
    work_date TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_attendance_zone_work_date ON attendance_sessions(zone_id, work_date);
CREATE INDEX IF NOT EXISTS idx_attendance_open ON attendance_sessions(zone_id, uid_hash, clock_out_at);
CREATE INDEX IF NOT EXISTS idx_attendance_member_id ON attendance_sessions(member_id);

-- 11. Hardware readers / devices
CREATE TABLE IF NOT EXISTS devices (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    zone_id TEXT REFERENCES zones(id) ON DELETE SET NULL,
    role TEXT NOT NULL CHECK (role IN ('in', 'out', 'toggle', 'door')),
    token_hash TEXT NOT NULL UNIQUE,
    token_prefix TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'revoked')),
    firmware_version TEXT,
    ip_address TEXT,
    last_seen_at TEXT,
    offline_notified INTEGER NOT NULL DEFAULT 0 CHECK (offline_notified IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_devices_zone_id ON devices(zone_id);
CREATE INDEX IF NOT EXISTS idx_devices_token_hash ON devices(token_hash);
CREATE INDEX IF NOT EXISTS idx_devices_status ON devices(status);

-- 12. Queued commands for edge devices (relay pulse, sync allowlist, enroll mode)
CREATE TABLE IF NOT EXISTS device_commands (
    id TEXT PRIMARY KEY,
    device_id TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
    command_type TEXT NOT NULL CHECK (command_type IN ('relay_pulse', 'sync_allowlist', 'enroll_mode')),
    payload_json TEXT NOT NULL DEFAULT '{}',
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'delivered', 'expired')),
    expires_at TEXT,
    created_by TEXT REFERENCES users(id) ON DELETE SET NULL,
    created_at TEXT NOT NULL,
    delivered_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_device_commands_pending ON device_commands(device_id, status);

-- 13. Scan event logs
CREATE TABLE IF NOT EXISTS scan_logs (
    id TEXT PRIMARY KEY,
    zone_id TEXT REFERENCES zones(id) ON DELETE SET NULL,
    device_id TEXT REFERENCES devices(id) ON DELETE SET NULL,
    member_id TEXT REFERENCES members(id) ON DELETE SET NULL,
    uid_hash TEXT NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('entry', 'exit', 'clock_in', 'clock_out', 'access_grant', 'access_deny', 'enroll_capture')),
    result TEXT NOT NULL CHECK (result IN ('granted', 'denied')),
    reason TEXT,
    is_offline_sync INTEGER NOT NULL DEFAULT 0 CHECK (is_offline_sync IN (0, 1)),
    scanned_at TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_scan_logs_scanned_at ON scan_logs(scanned_at);
CREATE INDEX IF NOT EXISTS idx_scan_logs_zone_id ON scan_logs(zone_id);
CREATE INDEX IF NOT EXISTS idx_scan_logs_member_id ON scan_logs(member_id);
CREATE INDEX IF NOT EXISTS idx_scan_logs_device_id ON scan_logs(device_id);

-- 14. Outgoing signed webhooks
CREATE TABLE IF NOT EXISTS webhooks (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    url TEXT NOT NULL,
    secret TEXT NOT NULL,
    events_json TEXT NOT NULL DEFAULT '[]',
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    last_status_code INTEGER,
    last_triggered_at TEXT,
    last_error TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- 15. Security & admin audit trail
CREATE TABLE IF NOT EXISTS audit_logs (
    id TEXT PRIMARY KEY,
    actor_user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
    actor_username TEXT NOT NULL,
    action TEXT NOT NULL,
    target_type TEXT NOT NULL,
    target_id TEXT,
    details_json TEXT NOT NULL DEFAULT '{}',
    ip_address TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_audit_logs_created_at ON audit_logs(created_at);
CREATE INDEX IF NOT EXISTS idx_audit_logs_action ON audit_logs(action);
