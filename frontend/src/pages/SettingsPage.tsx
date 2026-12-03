import React, { useCallback, useEffect, useState } from "react";
import {
  Copy,
  DatabaseBackup,
  Plus,
  Send,
  Sparkles,
  Trash2,
  UserPlus,
  Webhook,
} from "lucide-react";
import { useApp } from "../context/AppContext";
import { api, formatErrorMessage } from "../lib/api";
import type { ThemePreference } from "../lib/theme";
import type {
  CustomFieldDefinition,
  CustomFieldType,
  TerminologyConfig,
  UserPublic,
  UserRole,
  WebhookPublic,
} from "../types/api";

const TERMINOLOGY_PRESETS: Array<{ label: string; terms: TerminologyConfig }> = [
  {
    label: "Office / Workplace",
    terms: {
      member_singular: "Employee",
      member_plural: "Employees",
      zone_singular: "Area",
      zone_plural: "Areas",
      card_singular: "Badge",
      card_plural: "Badges",
      group_singular: "Department",
      group_plural: "Departments",
    },
  },
  {
    label: "Makerspace / Lab",
    terms: {
      member_singular: "Maker",
      member_plural: "Makers",
      zone_singular: "Lab",
      zone_plural: "Labs",
      card_singular: "Key",
      card_plural: "Keys",
      group_singular: "Tier",
      group_plural: "Tiers",
    },
  },
  {
    label: "Gym / Club",
    terms: {
      member_singular: "Member",
      member_plural: "Members",
      zone_singular: "Facility",
      zone_plural: "Facilities",
      card_singular: "Pass",
      card_plural: "Passes",
      group_singular: "Plan",
      group_plural: "Plans",
    },
  },
  {
    label: "School / Canteen",
    terms: {
      member_singular: "Student",
      member_plural: "Students",
      zone_singular: "Canteen",
      zone_plural: "Canteens",
      card_singular: "Card",
      card_plural: "Cards",
      group_singular: "Class",
      group_plural: "Classes",
    },
  },
];

const WEBHOOK_EVENTS = [
  "scan.granted",
  "scan.denied",
  "zone.capacity_reached",
  "device.offline",
];

export function SettingsPage() {
  const { fullSettings, themePref, setThemePref, refreshAuthAndSettings } = useApp();

  const [orgName, setOrgName] = useState("Eggman Access");
  const [logoUrl, setLogoUrl] = useState("");
  const [accentColor, setAccentColor] = useState("#2563eb");
  const [terminology, setTerminology] = useState<TerminologyConfig>({
    member_singular: "Member",
    member_plural: "Members",
    zone_singular: "Zone",
    zone_plural: "Zones",
    card_singular: "Card",
    card_plural: "Cards",
    group_singular: "Group",
    group_plural: "Groups",
  });
  const [customFields, setCustomFields] = useState<CustomFieldDefinition[]>([]);
  const [anonMode, setAnonMode] = useState(false);
  const [retentionDays, setRetentionDays] = useState("90");
  const [debounceSecs, setDebounceSecs] = useState("3");

  const [webhooks, setWebhooks] = useState<WebhookPublic[]>([]);
  const [whName, setWhName] = useState("");
  const [whUrl, setWhUrl] = useState("");
  const [whEvents, setWhEvents] = useState<string[]>(["scan.granted", "zone.capacity_reached"]);
  const [revealedSecret, setRevealedSecret] = useState<string | null>(null);

  const [users, setUsers] = useState<UserPublic[]>([]);
  const [uUsername, setUUsername] = useState("");
  const [uDisplay, setUDisplay] = useState("");
  const [uPassword, setUPassword] = useState("");
  const [uRole, setURole] = useState<UserRole>("operator");

  const [saving, setSaving] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!fullSettings) return;
    setOrgName(fullSettings.org_name);
    setLogoUrl(fullSettings.logo_url ?? "");
    setAccentColor(fullSettings.accent_color);
    setTerminology(fullSettings.terminology);
    setCustomFields(fullSettings.custom_fields);
    setAnonMode(fullSettings.anonymous_capacity_mode);
    setRetentionDays(String(fullSettings.retention_days));
    setDebounceSecs(String(fullSettings.default_debounce_secs));
  }, [fullSettings]);

  const loadAdminExtras = useCallback(async () => {
    try {
      const [wh, us] = await Promise.all([api.listWebhooks(), api.listUsers()]);
      setWebhooks(wh);
      setUsers(us);
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  }, []);

  useEffect(() => {
    void loadAdminExtras();
  }, [loadAdminExtras]);

  const handleSaveSettings = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      await api.updateSettings({
        org_name: orgName.trim(),
        logo_url: logoUrl.trim() || null,
        accent_color: accentColor,
        terminology,
        custom_fields: customFields,
        anonymous_capacity_mode: anonMode,
        retention_days: Number(retentionDays),
        default_debounce_secs: Number(debounceSecs),
      });
      await refreshAuthAndSettings();
      setNotice("Platform settings saved.");
    } catch (err) {
      setError(formatErrorMessage(err));
    } finally {
      setSaving(false);
    }
  };

  const addCustomField = () => {
    setCustomFields((prev) => [
      ...prev,
      {
        key: `field_${prev.length + 1}`,
        label: `Custom Field ${prev.length + 1}`,
        field_type: "text",
        required: false,
        options: [],
      },
    ]);
  };

  const handleCreateWebhook = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setError(null);
    try {
      const res = await api.createWebhook({
        name: whName.trim(),
        url: whUrl.trim(),
        events: whEvents,
      });
      setRevealedSecret(res.secret);
      setWhName("");
      setWhUrl("");
      await loadAdminExtras();
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleTestWebhook = async (id: string) => {
    setError(null);
    try {
      const res = await api.testWebhook(id);
      setNotice(
        res.error
          ? `Webhook test failed: ${res.error}`
          : `Webhook test delivered (HTTP ${res.status_code}).`
      );
      await loadAdminExtras();
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleDeleteWebhook = async (id: string) => {
    try {
      await api.deleteWebhook(id);
      await loadAdminExtras();
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleCreateUser = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setError(null);
    try {
      await api.createUser({
        username: uUsername.trim(),
        display_name: uDisplay.trim(),
        password: uPassword,
        role: uRole,
      });
      setUUsername("");
      setUDisplay("");
      setUPassword("");
      await loadAdminExtras();
      setNotice("System user created.");
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleToggleUser = async (u: UserPublic) => {
    try {
      await api.updateUser(u.id, { is_active: !u.is_active });
      await loadAdminExtras();
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleDeleteUser = async (u: UserPublic) => {
    if (!window.confirm(`Delete user "${u.username}"?`)) return;
    try {
      await api.deleteUser(u.id);
      await loadAdminExtras();
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleCleanup = async () => {
    try {
      const res = await api.triggerRetentionCleanup();
      setNotice(
        `Retention cleanup pruned ${res.deleted_scan_logs} scan log(s) and ${res.deleted_attendance_sessions} attendance session(s).`
      );
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  return (
    <div className="space-y-8">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">System Settings</h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            White-label branding, custom schema, privacy controls, webhooks &amp; RBAC users
          </p>
        </div>

        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={() => void handleCleanup()}
            className="rounded-xl border border-slate-200 bg-white px-3.5 py-2 text-sm font-medium shadow-xs hover:bg-slate-50 dark:border-slate-800 dark:bg-slate-900 dark:hover:bg-slate-800"
          >
            Run Retention Cleanup
          </button>
          <a
            href={api.backupDownloadUrl()}
            className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3.5 py-2 text-sm font-medium shadow-xs hover:bg-slate-50 dark:border-slate-800 dark:bg-slate-900 dark:hover:bg-slate-800"
          >
            <DatabaseBackup className="h-4 w-4" />
            <span>Backup SQLite DB</span>
          </a>
        </div>
      </div>

      {error && (
        <div
          role="alert"
          className="rounded-xl border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-700 dark:border-rose-900 dark:bg-rose-950/60 dark:text-rose-300"
        >
          {error}
        </div>
      )}

      {notice && (
        <div className="rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-700 dark:border-emerald-900 dark:bg-emerald-950/60 dark:text-emerald-300">
          {notice}
        </div>
      )}

      {/* Appearance (3-state Color Scheme) */}
      <section className="rounded-2xl border border-slate-200 bg-white p-5 shadow-xs dark:border-slate-800 dark:bg-slate-900">
        <h2 className="text-base font-semibold">Appearance</h2>
        <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
          Follow your operating system theme automatically or pin Light / Dark mode for this browser.
        </p>
        <div className="mt-3 inline-flex rounded-xl border border-slate-200 bg-slate-50 p-1 dark:border-slate-800 dark:bg-slate-950">
          {(["system", "light", "dark"] as ThemePreference[]).map((opt) => (
            <button
              key={opt}
              type="button"
              onClick={() => setThemePref(opt)}
              className={`rounded-lg px-3.5 py-1.5 text-xs font-semibold capitalize transition ${
                themePref === opt
                  ? "text-white shadow-xs"
                  : "text-slate-600 hover:text-slate-900 dark:text-slate-400 dark:hover:text-white"
              }`}
              style={themePref === opt ? { backgroundColor: "var(--accent)" } : undefined}
            >
              {opt}
            </button>
          ))}
        </div>
      </section>

      {/* Branding, Terminology, Custom Fields & Privacy Form */}
      <form
        onSubmit={handleSaveSettings}
        className="space-y-6 rounded-2xl border border-slate-200 bg-white p-5 shadow-xs dark:border-slate-800 dark:bg-slate-900"
      >
        <div className="space-y-4">
          <h2 className="text-base font-semibold">Branding &amp; White-Label</h2>
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
            <div>
              <label htmlFor="s-org" className="mb-1 block text-xs font-medium">
                Organization Name
              </label>
              <input
                id="s-org"
                type="text"
                required
                value={orgName}
                onChange={(e) => setOrgName(e.target.value)}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
            <div>
              <label htmlFor="s-logo" className="mb-1 block text-xs font-medium">
                Logo URL (optional)
              </label>
              <input
                id="s-logo"
                type="text"
                value={logoUrl}
                onChange={(e) => setLogoUrl(e.target.value)}
                placeholder="https://... or /logo.png"
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
            <div>
              <label htmlFor="s-color" className="mb-1 block text-xs font-medium">
                Accent Color
              </label>
              <div className="flex items-center gap-2">
                <input
                  id="s-color"
                  type="color"
                  value={accentColor}
                  onChange={(e) => setAccentColor(e.target.value)}
                  className="h-9 w-12 cursor-pointer rounded-lg border border-slate-300 bg-white p-0.5 dark:border-slate-700 dark:bg-slate-950"
                />
                <input
                  type="text"
                  value={accentColor}
                  onChange={(e) => setAccentColor(e.target.value)}
                  className="flex-1 rounded-xl border border-slate-300 bg-white px-3 py-2 font-mono text-sm dark:border-slate-700 dark:bg-slate-950"
                />
              </div>
            </div>
          </div>
        </div>

        {/* Terminology */}
        <div className="space-y-3 border-t border-slate-200 pt-5 dark:border-slate-800">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="text-base font-semibold">Modular Terminology</h2>
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="inline-flex items-center gap-1 text-xs text-slate-500">
                <Sparkles className="h-3.5 w-3.5" /> Presets:
              </span>
              {TERMINOLOGY_PRESETS.map((p) => (
                <button
                  key={p.label}
                  type="button"
                  onClick={() => setTerminology(p.terms)}
                  className="rounded-lg border border-slate-200 px-2 py-1 text-xs hover:bg-slate-50 dark:border-slate-700 dark:hover:bg-slate-800"
                >
                  {p.label}
                </button>
              ))}
            </div>
          </div>

          <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
            {(
              [
                ["member_singular", "Person (Singular)"],
                ["member_plural", "Person (Plural)"],
                ["zone_singular", "Zone (Singular)"],
                ["zone_plural", "Zone (Plural)"],
                ["card_singular", "Card (Singular)"],
                ["card_plural", "Card (Plural)"],
                ["group_singular", "Group (Singular)"],
                ["group_plural", "Group (Plural)"],
              ] as Array<[keyof TerminologyConfig, string]>
            ).map(([key, label]) => (
              <div key={key}>
                <label className="mb-1 block text-xs font-medium">{label}</label>
                <input
                  type="text"
                  required
                  value={terminology[key]}
                  onChange={(e) =>
                    setTerminology((prev) => ({ ...prev, [key]: e.target.value }))
                  }
                  className="w-full rounded-xl border border-slate-300 bg-white px-3 py-1.5 text-sm dark:border-slate-700 dark:bg-slate-950"
                />
              </div>
            ))}
          </div>
        </div>

        {/* Custom Fields Builder */}
        <div className="space-y-3 border-t border-slate-200 pt-5 dark:border-slate-800">
          <div className="flex items-center justify-between">
            <div>
              <h2 className="text-base font-semibold">Custom Member Schema</h2>
              <p className="text-xs text-slate-500 dark:text-slate-400">
                Add organization-specific fields without database migrations
              </p>
            </div>
            <button
              type="button"
              onClick={addCustomField}
              className="inline-flex items-center gap-1 rounded-xl border border-slate-200 px-3 py-1.5 text-xs font-medium hover:bg-slate-50 dark:border-slate-700 dark:hover:bg-slate-800"
            >
              <Plus className="h-3.5 w-3.5" />
              <span>Add Field</span>
            </button>
          </div>

          {customFields.map((cf, idx) => (
            <div
              key={idx}
              className="grid grid-cols-1 gap-2 rounded-xl border border-slate-200 bg-slate-50 p-3 sm:grid-cols-12 dark:border-slate-800 dark:bg-slate-950"
            >
              <input
                type="text"
                aria-label="Field key"
                value={cf.key}
                onChange={(e) =>
                  setCustomFields((prev) =>
                    prev.map((item, i) => (i === idx ? { ...item, key: e.target.value } : item))
                  )
                }
                placeholder="snake_case_key"
                className="sm:col-span-3 rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 font-mono text-xs dark:border-slate-700 dark:bg-slate-900"
              />
              <input
                type="text"
                aria-label="Field label"
                value={cf.label}
                onChange={(e) =>
                  setCustomFields((prev) =>
                    prev.map((item, i) => (i === idx ? { ...item, label: e.target.value } : item))
                  )
                }
                placeholder="Display Label"
                className="sm:col-span-3 rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
              />
              <select
                aria-label="Field type"
                value={cf.field_type}
                onChange={(e) =>
                  setCustomFields((prev) =>
                    prev.map((item, i) =>
                      i === idx
                        ? { ...item, field_type: e.target.value as CustomFieldType }
                        : item
                    )
                  )
                }
                className="sm:col-span-2 rounded-lg border border-slate-300 bg-white px-2 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
              >
                <option value="text">Text</option>
                <option value="number">Number</option>
                <option value="date">Date</option>
                <option value="boolean">Boolean</option>
                <option value="select">Select</option>
              </select>
              <input
                type="text"
                aria-label="Select options"
                disabled={cf.field_type !== "select"}
                value={cf.options.join(", ")}
                onChange={(e) =>
                  setCustomFields((prev) =>
                    prev.map((item, i) =>
                      i === idx
                        ? {
                            ...item,
                            options: e.target.value
                              .split(",")
                              .map((s) => s.trim())
                              .filter(Boolean),
                          }
                        : item
                    )
                  )
                }
                placeholder="opt1, opt2..."
                className="sm:col-span-2 rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs disabled:opacity-40 dark:border-slate-700 dark:bg-slate-900"
              />
              <div className="sm:col-span-2 flex items-center justify-between gap-2">
                <label className="inline-flex items-center gap-1 text-xs">
                  <input
                    type="checkbox"
                    checked={cf.required}
                    onChange={(e) =>
                      setCustomFields((prev) =>
                        prev.map((item, i) =>
                          i === idx ? { ...item, required: e.target.checked } : item
                        )
                      )
                    }
                  />
                  <span>Req</span>
                </label>
                <button
                  type="button"
                  onClick={() =>
                    setCustomFields((prev) => prev.filter((_, i) => i !== idx))
                  }
                  aria-label="Remove field"
                  className="rounded-lg p-1 text-rose-600 hover:bg-rose-50 dark:text-rose-400"
                >
                  <Trash2 className="h-4 w-4" />
                </button>
              </div>
            </div>
          ))}
        </div>

        {/* Privacy, Retention & Debounce */}
        <div className="space-y-3 border-t border-slate-200 pt-5 dark:border-slate-800">
          <h2 className="text-base font-semibold">Privacy, Retention &amp; Debounce</h2>
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
            <label className="flex items-center gap-2.5 rounded-xl border border-slate-200 p-3 text-sm dark:border-slate-800">
              <input
                type="checkbox"
                checked={anonMode}
                onChange={(e) => setAnonMode(e.target.checked)}
              />
              <div>
                <p className="font-medium">Anonymous Capacity Mode</p>
                <p className="text-xs text-slate-500">
                  Never link occupancy scans to personal names
                </p>
              </div>
            </label>
            <div>
              <label htmlFor="s-ret" className="mb-1 block text-xs font-medium">
                Log Retention (days, 0 = forever)
              </label>
              <input
                id="s-ret"
                type="number"
                min={0}
                value={retentionDays}
                onChange={(e) => setRetentionDays(e.target.value)}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
            <div>
              <label htmlFor="s-deb" className="mb-1 block text-xs font-medium">
                Scan Debounce Cooldown (seconds)
              </label>
              <input
                id="s-deb"
                type="number"
                min={0}
                max={300}
                value={debounceSecs}
                onChange={(e) => setDebounceSecs(e.target.value)}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
          </div>
        </div>

        <div className="flex justify-end border-t border-slate-200 pt-4 dark:border-slate-800">
          <button
            type="submit"
            disabled={saving}
            className="rounded-xl px-5 py-2.5 text-sm font-semibold text-white shadow-xs"
            style={{ backgroundColor: "var(--accent)" }}
          >
            {saving ? "Saving..." : "Save Configuration"}
          </button>
        </div>
      </form>

      {/* Webhooks Manager */}
      <section className="space-y-4 rounded-2xl border border-slate-200 bg-white p-5 shadow-xs dark:border-slate-800 dark:bg-slate-900">
        <div className="flex items-center gap-2">
          <Webhook className="h-5 w-5" />
          <h2 className="text-base font-semibold">Outgoing Signed Webhooks</h2>
        </div>

        {revealedSecret && (
          <div className="flex items-center justify-between gap-2 rounded-xl border border-amber-300 bg-amber-50 p-3 text-xs dark:border-amber-800 dark:bg-amber-950/50">
            <div>
              <span className="font-semibold">Signing Secret (copy once): </span>
              <code className="font-mono">{revealedSecret}</code>
            </div>
            <button
              type="button"
              onClick={() => void navigator.clipboard.writeText(revealedSecret)}
              className="inline-flex items-center gap-1 rounded-lg bg-amber-600 px-2.5 py-1 text-white"
            >
              <Copy className="h-3 w-3" /> Copy
            </button>
          </div>
        )}

        <form onSubmit={handleCreateWebhook} className="space-y-3 rounded-xl border border-slate-200 bg-slate-50 p-3.5 dark:border-slate-800 dark:bg-slate-950">
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            <input
              type="text"
              required
              value={whName}
              onChange={(e) => setWhName(e.target.value)}
              placeholder="Webhook name (e.g. Home Assistant)"
              className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-900"
            />
            <input
              type="url"
              required
              value={whUrl}
              onChange={(e) => setWhUrl(e.target.value)}
              placeholder="https://example.com/webhook"
              className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-900"
            />
          </div>
          <div className="flex flex-wrap items-center gap-3">
            {WEBHOOK_EVENTS.map((ev) => {
              const checked = whEvents.includes(ev);
              return (
                <label key={ev} className="inline-flex items-center gap-1.5 text-xs">
                  <input
                    type="checkbox"
                    checked={checked}
                    onChange={() =>
                      setWhEvents((prev) =>
                        checked ? prev.filter((x) => x !== ev) : [...prev, ev]
                      )
                    }
                  />
                  <code>{ev}</code>
                </label>
              );
            })}
            <button
              type="submit"
              className="ml-auto rounded-xl px-4 py-1.5 text-xs font-semibold text-white"
              style={{ backgroundColor: "var(--accent)" }}
            >
              Add Webhook
            </button>
          </div>
        </form>

        <div className="divide-y divide-slate-200 rounded-xl border border-slate-200 dark:divide-slate-800 dark:border-slate-800">
          {webhooks.length === 0 ? (
            <p className="p-4 text-center text-sm text-slate-500">No webhooks configured.</p>
          ) : (
            webhooks.map((w) => (
              <div
                key={w.id}
                className="flex flex-wrap items-center justify-between gap-2 px-4 py-3 text-sm"
              >
                <div className="min-w-0">
                  <p className="font-semibold">{w.name}</p>
                  <p className="truncate font-mono text-xs text-slate-500">{w.url}</p>
                  <p className="mt-0.5 text-xs text-slate-400">
                    Events: {w.events.join(", ")} • Last HTTP: {w.last_status_code ?? "—"}
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => void handleTestWebhook(w.id)}
                    className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2.5 py-1 text-xs font-medium hover:bg-slate-50 dark:border-slate-700 dark:hover:bg-slate-800"
                  >
                    <Send className="h-3.5 w-3.5" /> Test
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleDeleteWebhook(w.id)}
                    aria-label={`Delete ${w.name}`}
                    className="rounded-lg p-1.5 text-rose-600 hover:bg-rose-50 dark:text-rose-400"
                  >
                    <Trash2 className="h-4 w-4" />
                  </button>
                </div>
              </div>
            ))
          )}
        </div>
      </section>

      {/* Users & RBAC */}
      <section className="space-y-4 rounded-2xl border border-slate-200 bg-white p-5 shadow-xs dark:border-slate-800 dark:bg-slate-900">
        <div className="flex items-center gap-2">
          <UserPlus className="h-5 w-5" />
          <h2 className="text-base font-semibold">System Users &amp; RBAC</h2>
        </div>

        <form onSubmit={handleCreateUser} className="grid grid-cols-1 gap-2 rounded-xl border border-slate-200 bg-slate-50 p-3.5 sm:grid-cols-5 dark:border-slate-800 dark:bg-slate-950">
          <input
            type="text"
            required
            minLength={3}
            value={uUsername}
            onChange={(e) => setUUsername(e.target.value)}
            placeholder="Username"
            className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-900"
          />
          <input
            type="text"
            required
            value={uDisplay}
            onChange={(e) => setUDisplay(e.target.value)}
            placeholder="Display Name"
            className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-900"
          />
          <input
            type="password"
            required
            minLength={10}
            value={uPassword}
            onChange={(e) => setUPassword(e.target.value)}
            placeholder="Password (10+ chars)"
            className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-900"
          />
          <select
            aria-label="User role"
            value={uRole}
            onChange={(e) => setURole(e.target.value as UserRole)}
            className="rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-900"
          >
            <option value="operator">Operator</option>
            <option value="admin">Admin</option>
            <option value="kiosk">Kiosk</option>
          </select>
          <button
            type="submit"
            className="rounded-xl px-4 py-2 text-sm font-semibold text-white"
            style={{ backgroundColor: "var(--accent)" }}
          >
            Create User
          </button>
        </form>

        <div className="divide-y divide-slate-200 rounded-xl border border-slate-200 dark:divide-slate-800 dark:border-slate-800">
          {users.map((u) => (
            <div
              key={u.id}
              className="flex flex-wrap items-center justify-between gap-2 px-4 py-2.5 text-sm"
            >
              <div>
                <span className="font-semibold">{u.display_name}</span>{" "}
                <span className="font-mono text-xs text-slate-500">@{u.username}</span>
                <span className="ml-2 rounded-md bg-slate-100 px-2 py-0.5 text-xs uppercase dark:bg-slate-800">
                  {u.role}
                </span>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => void handleToggleUser(u)}
                  className={`rounded-full px-2.5 py-0.5 text-xs font-semibold ${
                    u.is_active
                      ? "bg-emerald-100 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300"
                      : "bg-slate-200 text-slate-700 dark:bg-slate-800 dark:text-slate-300"
                  }`}
                >
                  {u.is_active ? "Active" : "Disabled"}
                </button>
                <button
                  type="button"
                  onClick={() => void handleDeleteUser(u)}
                  aria-label={`Delete ${u.username}`}
                  className="rounded-lg p-1.5 text-rose-600 hover:bg-rose-50 dark:text-rose-400"
                >
                  <Trash2 className="h-4 w-4" />
                </button>
              </div>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}
