import type {
  ApiErrorEnvelope,
  AppSettings,
  AttendanceReportResponse,
  AuditListResponse,
  AuthStatusResponse,
  AuthUserResponse,
  CardPublic,
  CreateMemberRequest,
  CreatedWebhookResponse,
  CsvImportResponse,
  DeviceCommandOut,
  DevicePublic,
  DeviceRole,
  EnrollModeResponse,
  GroupPublic,
  KioskZoneView,
  MemberListResponse,
  MemberPublic,
  ProvisionedDeviceResponse,
  PublicSettings,
  RetentionCleanupResult,
  ScanLogListResponse,
  UpdateMemberRequest,
  UpdateSettingsRequest,
  UserPublic,
  UserRole,
  WebhookDeliveryResult,
  WebhookPublic,
  ZoneAccessRulePublic,
  ZoneDetailResponse,
  ZoneMode,
  ZonePublic,
} from "../types/api";

export class ApiError extends Error {
  status: number;
  code: string;
  details?: string[];

  constructor(status: number, code: string, message: string, details?: string[]) {
    super(message);
    this.status = status;
    this.code = code;
    this.details = details;
  }
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  if (init?.body && typeof init.body === "string" && !headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json");
  }

  const resp = await fetch(`/api/v1${path}`, {
    ...init,
    headers,
    credentials: "include",
  });

  if (!resp.ok) {
    let errBody: ApiErrorEnvelope | null = null;
    try {
      errBody = (await resp.json()) as ApiErrorEnvelope;
    } catch {
      errBody = null;
    }
    if (errBody?.error) {
      throw new ApiError(
        resp.status,
        errBody.error.code,
        errBody.error.message,
        errBody.error.details
      );
    }
    throw new ApiError(resp.status, "http_error", `Request failed with HTTP ${resp.status}`);
  }

  if (resp.status === 204) {
    return undefined as T;
  }

  return (await resp.json()) as T;
}

function buildQuery(params: Record<string, string | number | undefined | null>): string {
  const sp = new URLSearchParams();
  for (const [k, v] of Object.entries(params)) {
    if (v !== undefined && v !== null && String(v).trim() !== "") {
      sp.set(k, String(v));
    }
  }
  const s = sp.toString();
  return s ? `?${s}` : "";
}

export const api = {
  // Auth
  authStatus: () => request<AuthStatusResponse>("/auth/status"),
  initialSetup: (data: { username: string; display_name: string; password: string }) =>
    request<AuthUserResponse>("/auth/setup", { method: "POST", body: JSON.stringify(data) }),
  login: (data: { username: string; password: string }) =>
    request<AuthUserResponse>("/auth/login", { method: "POST", body: JSON.stringify(data) }),
  logout: () => request<void>("/auth/logout", { method: "POST" }),
  me: () => request<AuthUserResponse>("/auth/me"),

  // Settings
  getPublicSettings: () => request<PublicSettings>("/settings/public"),
  getSettings: () => request<AppSettings>("/settings"),
  updateSettings: (data: UpdateSettingsRequest) =>
    request<AppSettings>("/settings", { method: "PUT", body: JSON.stringify(data) }),

  // Users
  listUsers: () => request<UserPublic[]>("/users"),
  createUser: (data: {
    username: string;
    display_name: string;
    password: string;
    role: UserRole;
  }) => request<UserPublic>("/users", { method: "POST", body: JSON.stringify(data) }),
  updateUser: (
    id: string,
    data: {
      display_name?: string;
      password?: string;
      role?: UserRole;
      is_active?: boolean;
    }
  ) => request<UserPublic>(`/users/${id}`, { method: "PATCH", body: JSON.stringify(data) }),
  deleteUser: (id: string) => request<void>(`/users/${id}`, { method: "DELETE" }),

  // Groups
  listGroups: () => request<GroupPublic[]>("/groups"),
  createGroup: (data: { name: string; description?: string | null }) =>
    request<GroupPublic>("/groups", { method: "POST", body: JSON.stringify(data) }),
  updateGroup: (id: string, data: { name?: string; description?: string | null }) =>
    request<GroupPublic>(`/groups/${id}`, { method: "PATCH", body: JSON.stringify(data) }),
  deleteGroup: (id: string) => request<void>(`/groups/${id}`, { method: "DELETE" }),

  // Members & Cards
  listMembers: (params: {
    q?: string;
    status?: string;
    group_id?: string;
    limit?: number;
    offset?: number;
  }) => request<MemberListResponse>(`/members${buildQuery(params)}`),
  getMember: (id: string) => request<MemberPublic>(`/members/${id}`),
  createMember: (data: CreateMemberRequest) =>
    request<MemberPublic>("/members", { method: "POST", body: JSON.stringify(data) }),
  updateMember: (id: string, data: UpdateMemberRequest) =>
    request<MemberPublic>(`/members/${id}`, { method: "PATCH", body: JSON.stringify(data) }),
  deleteMember: (id: string) => request<void>(`/members/${id}`, { method: "DELETE" }),
  enrollCard: (
    memberId: string,
    data: { uid: string; label?: string | null; expires_at?: string | null }
  ) =>
    request<CardPublic>(`/members/${memberId}/cards`, {
      method: "POST",
      body: JSON.stringify(data),
    }),
  updateCard: (
    cardId: string,
    data: { label?: string | null; is_active?: boolean; expires_at?: string | null }
  ) => request<CardPublic>(`/cards/${cardId}`, { method: "PATCH", body: JSON.stringify(data) }),
  deleteCard: (cardId: string) => request<void>(`/cards/${cardId}`, { method: "DELETE" }),
  importMembersCsv: (csvText: string) =>
    request<CsvImportResponse>("/members/import.csv", {
      method: "POST",
      headers: { "Content-Type": "text/csv; charset=utf-8" },
      body: csvText,
    }),

  // Zones & Access Rules & Kiosk
  listZones: () => request<ZonePublic[]>("/zones"),
  getZoneDetail: (id: string) => request<ZoneDetailResponse>(`/zones/${id}`),
  createZone: (data: {
    name: string;
    description?: string | null;
    mode: ZoneMode;
    max_capacity?: number | null;
    warn_threshold_pct?: number;
    full_threshold_pct?: number;
    is_active?: boolean;
  }) => request<ZonePublic>("/zones", { method: "POST", body: JSON.stringify(data) }),
  updateZone: (
    id: string,
    data: {
      name?: string;
      description?: string | null;
      mode?: ZoneMode;
      max_capacity?: number | null;
      warn_threshold_pct?: number;
      full_threshold_pct?: number;
      is_active?: boolean;
    }
  ) => request<ZonePublic>(`/zones/${id}`, { method: "PATCH", body: JSON.stringify(data) }),
  deleteZone: (id: string) => request<void>(`/zones/${id}`, { method: "DELETE" }),
  overrideOccupancy: (id: string, data: { count: number; clear_presence?: boolean }) =>
    request<ZonePublic>(`/zones/${id}/occupancy-override`, {
      method: "POST",
      body: JSON.stringify(data),
    }),
  listZoneRules: (zoneId: string) => request<ZoneAccessRulePublic[]>(`/zones/${zoneId}/rules`),
  createZoneRule: (
    zoneId: string,
    data: {
      group_id: string;
      days_of_week: string;
      start_time: string;
      end_time: string;
      timezone: string;
    }
  ) =>
    request<ZoneAccessRulePublic>(`/zones/${zoneId}/rules`, {
      method: "POST",
      body: JSON.stringify(data),
    }),
  deleteZoneRule: (zoneId: string, ruleId: string) =>
    request<void>(`/zones/${zoneId}/rules/${ruleId}`, { method: "DELETE" }),
  listKioskZones: () => request<KioskZoneView[]>("/kiosk/zones"),
  getKioskZone: (zoneId: string, token?: string) =>
    request<KioskZoneView>(`/kiosk/zones/${zoneId}${buildQuery({ token })}`),

  // Devices
  listDevices: () => request<DevicePublic[]>("/devices"),
  provisionDevice: (data: { name: string; zone_id: string | null; role: DeviceRole }) =>
    request<ProvisionedDeviceResponse>("/devices", {
      method: "POST",
      body: JSON.stringify(data),
    }),
  updateDevice: (
    id: string,
    data: { name?: string; zone_id?: string | null; role?: DeviceRole }
  ) => request<DevicePublic>(`/devices/${id}`, { method: "PATCH", body: JSON.stringify(data) }),
  revokeDevice: (id: string) =>
    request<DevicePublic>(`/devices/${id}/revoke`, { method: "POST" }),
  rotateDeviceToken: (id: string) =>
    request<ProvisionedDeviceResponse>(`/devices/${id}/rotate-token`, { method: "POST" }),
  pulseDoor: (id: string, durationMs = 3000) =>
    request<DeviceCommandOut>(`/devices/${id}/pulse`, {
      method: "POST",
      body: JSON.stringify({ duration_ms: durationMs }),
    }),
  startEnrollMode: (id: string, durationSecs = 30) =>
    request<EnrollModeResponse>(`/devices/${id}/enroll-mode`, {
      method: "POST",
      body: JSON.stringify({ duration_secs: durationSecs }),
    }),
  cancelEnrollMode: (id: string) =>
    request<void>(`/devices/${id}/enroll-mode`, { method: "DELETE" }),

  // Logs, Reports, System
  listScanLogs: (params: {
    from?: string;
    to?: string;
    zone_id?: string;
    member_id?: string;
    result?: string;
    action?: string;
    limit?: number;
    offset?: number;
  }) => request<ScanLogListResponse>(`/scan-logs${buildQuery(params)}`),
  getAttendanceReport: (params: {
    from?: string;
    to?: string;
    zone_id?: string;
    member_id?: string;
  }) => request<AttendanceReportResponse>(`/reports/attendance${buildQuery(params)}`),
  listAuditLogs: (params: {
    limit?: number;
    offset?: number;
    action?: string;
    actor_username?: string;
  }) => request<AuditListResponse>(`/audit-logs${buildQuery(params)}`),
  triggerRetentionCleanup: () =>
    request<RetentionCleanupResult>("/system/retention-cleanup", { method: "POST" }),

  // Webhooks
  listWebhooks: () => request<WebhookPublic[]>("/webhooks"),
  createWebhook: (data: {
    name: string;
    url: string;
    events: string[];
    secret?: string;
    is_active?: boolean;
  }) =>
    request<CreatedWebhookResponse>("/webhooks", {
      method: "POST",
      body: JSON.stringify(data),
    }),
  updateWebhook: (
    id: string,
    data: {
      name?: string;
      url?: string;
      events?: string[];
      is_active?: boolean;
      rotate_secret?: boolean;
    }
  ) => request<WebhookPublic>(`/webhooks/${id}`, { method: "PATCH", body: JSON.stringify(data) }),
  deleteWebhook: (id: string) => request<void>(`/webhooks/${id}`, { method: "DELETE" }),
  testWebhook: (id: string) =>
    request<WebhookDeliveryResult>(`/webhooks/${id}/test`, { method: "POST" }),

  // Direct download URLs
  exportMembersCsvUrl: () => "/api/v1/members/export.csv",
  exportScanLogsCsvUrl: (params: Record<string, string | undefined>) =>
    `/api/v1/scan-logs/export.csv${buildQuery(params)}`,
  exportAttendanceCsvUrl: (params: Record<string, string | undefined>) =>
    `/api/v1/reports/attendance/export.csv${buildQuery(params)}`,
  backupDownloadUrl: () => "/api/v1/system/backup",
};

export function formatErrorMessage(err: unknown): string {
  if (err instanceof ApiError) {
    if (err.details && err.details.length > 0) {
      return `${err.message}: ${err.details.join("; ")}`;
    }
    return err.message;
  }
  if (err instanceof Error) {
    return err.message;
  }
  return "An unexpected error occurred";
}
