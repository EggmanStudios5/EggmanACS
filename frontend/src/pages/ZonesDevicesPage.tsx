import React, { useCallback, useEffect, useState } from "react";
import {
  Copy,
  Cpu,
  DoorOpen,
  KeyRound,
  Plus,
  RotateCw,
  ShieldBan,
  SlidersHorizontal,
  Trash2,
} from "lucide-react";
import { ModalDialog } from "../components/ModalDialog";
import { useApp } from "../context/AppContext";
import { api, formatErrorMessage } from "../lib/api";
import type {
  DevicePublic,
  DeviceRole,
  GroupPublic,
  ZoneDetailResponse,
  ZoneMode,
  ZonePublic,
} from "../types/api";

const WEEKDAYS = [
  { id: "1", label: "Mon" },
  { id: "2", label: "Tue" },
  { id: "3", label: "Wed" },
  { id: "4", label: "Thu" },
  { id: "5", label: "Fri" },
  { id: "6", label: "Sat" },
  { id: "7", label: "Sun" },
];

export function ZonesDevicesPage() {
  const { user, publicSettings } = useApp();
  const terms = publicSettings.terminology;
  const isAdmin = user?.role === "admin";

  const [zones, setZones] = useState<ZonePublic[]>([]);
  const [devices, setDevices] = useState<DevicePublic[]>([]);
  const [groups, setGroups] = useState<GroupPublic[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [revealedToken, setRevealedToken] = useState<{ name: string; token: string } | null>(
    null
  );

  // Zone Create/Edit Modal
  const [zoneModalOpen, setZoneModalOpen] = useState(false);
  const [editingZone, setEditingZone] = useState<ZonePublic | null>(null);
  const [zName, setZName] = useState("");
  const [zDesc, setZDesc] = useState("");
  const [zMode, setZMode] = useState<ZoneMode>("occupancy");
  const [zCap, setZCap] = useState("");
  const [zWarn, setZWarn] = useState("75");
  const [zFull, setZFull] = useState("95");
  const [zActive, setZActive] = useState(true);

  // Zone Detail / Rules / Override Modal
  const [detailModal, setDetailModal] = useState<ZoneDetailResponse | null>(null);
  const [overrideCount, setOverrideCount] = useState("0");
  const [clearPresence, setClearPresence] = useState(false);
  const [ruleGroupId, setRuleGroupId] = useState("");
  const [ruleDays, setRuleDays] = useState<string[]>(["1", "2", "3", "4", "5"]);
  const [ruleStart, setRuleStart] = useState("07:00");
  const [ruleEnd, setRuleEnd] = useState("18:00");
  const [ruleTz, setRuleTz] = useState(
    Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC"
  );

  // Device Create/Edit Modal
  const [deviceModalOpen, setDeviceModalOpen] = useState(false);
  const [editingDevice, setEditingDevice] = useState<DevicePublic | null>(null);
  const [dName, setDName] = useState("");
  const [dZoneId, setDZoneId] = useState("");
  const [dRole, setDRole] = useState<DeviceRole>("toggle");

  const loadAll = useCallback(async () => {
    setError(null);
    try {
      const [z, d, g] = await Promise.all([
        api.listZones(),
        api.listDevices(),
        api.listGroups(),
      ]);
      setZones(z);
      setDevices(d);
      setGroups(g);
      if (g.length > 0 && !ruleGroupId) {
        setRuleGroupId(g[0].id);
      }
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  }, [ruleGroupId]);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  const openCreateZone = () => {
    setEditingZone(null);
    setZName("");
    setZDesc("");
    setZMode("occupancy");
    setZCap("");
    setZWarn("75");
    setZFull("95");
    setZActive(true);
    setZoneModalOpen(true);
  };

  const openEditZone = (z: ZonePublic) => {
    setEditingZone(z);
    setZName(z.name);
    setZDesc(z.description ?? "");
    setZMode(z.mode);
    setZCap(z.max_capacity === null ? "" : String(z.max_capacity));
    setZWarn(String(z.warn_threshold_pct));
    setZFull(String(z.full_threshold_pct));
    setZActive(z.is_active);
    setZoneModalOpen(true);
  };

  const handleSaveZone = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setError(null);
    const maxCap = zCap.trim() === "" ? null : Number(zCap);
    try {
      if (editingZone) {
        await api.updateZone(editingZone.id, {
          name: zName.trim(),
          description: zDesc.trim() || null,
          mode: zMode,
          max_capacity: maxCap,
          warn_threshold_pct: Number(zWarn),
          full_threshold_pct: Number(zFull),
          is_active: zActive,
        });
      } else {
        await api.createZone({
          name: zName.trim(),
          description: zDesc.trim() || null,
          mode: zMode,
          max_capacity: maxCap,
          warn_threshold_pct: Number(zWarn),
          full_threshold_pct: Number(zFull),
          is_active: zActive,
        });
      }
      setZoneModalOpen(false);
      await loadAll();
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleDeleteZone = async (z: ZonePublic) => {
    if (!window.confirm(`Delete ${terms.zone_singular.toLowerCase()} "${z.name}"?`)) return;
    try {
      await api.deleteZone(z.id);
      await loadAll();
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const openZoneDetail = async (zoneId: string) => {
    try {
      const detail = await api.getZoneDetail(zoneId);
      setDetailModal(detail);
      setOverrideCount(String(detail.zone.current_occupancy));
      setClearPresence(false);
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleOverride = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (!detailModal) return;
    try {
      await api.overrideOccupancy(detailModal.zone.id, {
        count: Number(overrideCount),
        clear_presence: clearPresence,
      });
      await openZoneDetail(detailModal.zone.id);
      await loadAll();
      setNotice("Occupancy count overridden.");
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleCreateRule = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (!detailModal || !ruleGroupId) return;
    try {
      await api.createZoneRule(detailModal.zone.id, {
        group_id: ruleGroupId,
        days_of_week: ruleDays.join(","),
        start_time: ruleStart,
        end_time: ruleEnd,
        timezone: ruleTz.trim(),
      });
      await openZoneDetail(detailModal.zone.id);
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleDeleteRule = async (ruleId: string) => {
    if (!detailModal) return;
    try {
      await api.deleteZoneRule(detailModal.zone.id, ruleId);
      await openZoneDetail(detailModal.zone.id);
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const openCreateDevice = () => {
    setEditingDevice(null);
    setDName("");
    setDZoneId(zones[0]?.id ?? "");
    setDRole("toggle");
    setDeviceModalOpen(true);
  };

  const openEditDevice = (d: DevicePublic) => {
    setEditingDevice(d);
    setDName(d.name);
    setDZoneId(d.zone_id ?? "");
    setDRole(d.role);
    setDeviceModalOpen(true);
  };

  const handleSaveDevice = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setError(null);
    try {
      if (editingDevice) {
        await api.updateDevice(editingDevice.id, {
          name: dName.trim(),
          zone_id: dZoneId || null,
          role: dRole,
        });
      } else {
        const res = await api.provisionDevice({
          name: dName.trim(),
          zone_id: dZoneId || null,
          role: dRole,
        });
        setRevealedToken({ name: res.device.name, token: res.device_token });
      }
      setDeviceModalOpen(false);
      await loadAll();
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleRevokeDevice = async (d: DevicePublic) => {
    if (!window.confirm(`Revoke reader "${d.name}"? It will immediately stop authenticating.`)) {
      return;
    }
    try {
      await api.revokeDevice(d.id);
      await loadAll();
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handleRotateToken = async (d: DevicePublic) => {
    try {
      const res = await api.rotateDeviceToken(d.id);
      setRevealedToken({ name: res.device.name, token: res.device_token });
      await loadAll();
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const handlePulse = async (d: DevicePublic) => {
    try {
      await api.pulseDoor(d.id, 3000);
      setNotice(`3s door relay pulse queued for "${d.name}".`);
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  const copyText = async (text: string, label: string) => {
    try {
      await navigator.clipboard.writeText(text);
      setNotice(`${label} copied to clipboard.`);
    } catch {
      setNotice(`Could not auto-copy; please copy manually.`);
    }
  };

  return (
    <div className="space-y-8">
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

      {revealedToken && (
        <div className="rounded-2xl border border-amber-300 bg-amber-50 p-4 dark:border-amber-800 dark:bg-amber-950/50">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <p className="text-sm font-semibold text-amber-900 dark:text-amber-200">
                One-Time Device Token for “{revealedToken.name}”
              </p>
              <p className="text-xs text-amber-700 dark:text-amber-300">
                Save this token now and enter it into the ESP32/ESP8266 setup portal. It will not
                be shown again.
              </p>
            </div>
            <button
              type="button"
              onClick={() => void copyText(revealedToken.token, "Device token")}
              className="inline-flex items-center gap-1.5 rounded-xl bg-amber-600 px-3 py-1.5 text-xs font-semibold text-white hover:bg-amber-700"
            >
              <Copy className="h-3.5 w-3.5" />
              <span>Copy Token</span>
            </button>
          </div>
          <pre className="mt-2 overflow-x-auto rounded-xl bg-white/80 p-2.5 font-mono text-xs text-slate-900 dark:bg-slate-950 dark:text-amber-100">
            {revealedToken.token}
          </pre>
        </div>
      )}

      {/* Zones Section */}
      <section className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h1 className="text-2xl font-bold tracking-tight">{terms.zone_plural}</h1>
            <p className="text-sm text-slate-500 dark:text-slate-400">
              Configure occupancy limits, attendance zones, and access schedules
            </p>
          </div>
          {isAdmin && (
            <button
              type="button"
              onClick={openCreateZone}
              className="inline-flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-sm font-semibold text-white shadow-xs hover:opacity-95"
              style={{ backgroundColor: "var(--accent)" }}
            >
              <Plus className="h-4 w-4" />
              <span>New {terms.zone_singular}</span>
            </button>
          )}
        </div>

        <div className="grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3">
          {zones.map((z) => (
            <div
              key={z.id}
              className="flex flex-col justify-between rounded-2xl border border-slate-200 bg-white p-5 shadow-xs dark:border-slate-800 dark:bg-slate-900"
            >
              <div>
                <div className="flex items-start justify-between gap-2">
                  <div>
                    <h2 className="font-semibold">{z.name}</h2>
                    <span className="mt-1 inline-block rounded-md bg-slate-100 px-2 py-0.5 text-xs font-medium capitalize dark:bg-slate-800">
                      {z.mode.replace("_", " ")}
                    </span>
                  </div>
                  <span
                    className={`rounded-full px-2 py-0.5 text-xs font-semibold ${
                      z.is_active
                        ? "bg-emerald-100 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300"
                        : "bg-slate-200 text-slate-600 dark:bg-slate-800 dark:text-slate-400"
                    }`}
                  >
                    {z.is_active ? "Active" : "Inactive"}
                  </span>
                </div>
                {z.description && (
                  <p className="mt-2 text-xs text-slate-500 dark:text-slate-400">
                    {z.description}
                  </p>
                )}
                <div className="mt-3 text-sm">
                  <span className="font-semibold">{z.current_occupancy}</span>
                  {z.max_capacity !== null && (
                    <span className="text-slate-500"> / {z.max_capacity} cap</span>
                  )}
                  <span className="ml-3 text-xs text-slate-500">{z.device_count} reader(s)</span>
                </div>
              </div>

              <div className="mt-4 flex flex-wrap items-center gap-2 border-t border-slate-100 pt-3 dark:border-slate-800">
                <button
                  type="button"
                  onClick={() => void openZoneDetail(z.id)}
                  className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2.5 py-1.5 text-xs font-medium hover:bg-slate-50 dark:border-slate-700 dark:hover:bg-slate-800"
                >
                  <SlidersHorizontal className="h-3.5 w-3.5" />
                  <span>Manage / Rules</span>
                </button>
                {isAdmin && (
                  <>
                    <button
                      type="button"
                      onClick={() => openEditZone(z)}
                      className="rounded-lg border border-slate-200 px-2.5 py-1.5 text-xs font-medium hover:bg-slate-50 dark:border-slate-700 dark:hover:bg-slate-800"
                    >
                      Edit
                    </button>
                    <button
                      type="button"
                      onClick={() => void handleDeleteZone(z)}
                      className="ml-auto rounded-lg p-1.5 text-rose-600 hover:bg-rose-50 dark:text-rose-400 dark:hover:bg-rose-950/40"
                      aria-label={`Delete ${z.name}`}
                    >
                      <Trash2 className="h-4 w-4" />
                    </button>
                  </>
                )}
              </div>
            </div>
          ))}
        </div>
      </section>

      {/* Devices Section */}
      <section className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-xl font-bold tracking-tight">RFID Readers &amp; Controllers</h2>
            <p className="text-sm text-slate-500 dark:text-slate-400">
              Provision device tokens, monitor firmware heartbeats, and trigger remote door pulses
            </p>
          </div>
          {isAdmin && (
            <button
              type="button"
              onClick={openCreateDevice}
              className="inline-flex items-center gap-1.5 rounded-xl px-3.5 py-2 text-sm font-semibold text-white shadow-xs hover:opacity-95"
              style={{ backgroundColor: "var(--accent)" }}
            >
              <Cpu className="h-4 w-4" />
              <span>Provision Reader</span>
            </button>
          )}
        </div>

        <div className="overflow-hidden rounded-2xl border border-slate-200 bg-white shadow-xs dark:border-slate-800 dark:bg-slate-900">
          <div tabIndex={0} role="region" aria-label="Devices table" className="overflow-x-auto">
            <table className="w-full border-collapse text-left text-sm">
              <thead className="border-b border-slate-200 bg-slate-50 text-xs font-semibold uppercase tracking-wider text-slate-500 dark:border-slate-800 dark:bg-slate-800/90 dark:text-slate-300">
                <tr>
                  <th scope="col" className="px-4 py-3">Reader</th>
                  <th scope="col" className="px-4 py-3">{terms.zone_singular}</th>
                  <th scope="col" className="px-4 py-3">Role</th>
                  <th scope="col" className="px-4 py-3">Status</th>
                  <th scope="col" className="px-4 py-3">Last Seen / FW</th>
                  <th scope="col" className="px-4 py-3 text-right">Actions</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                {devices.length === 0 ? (
                  <tr>
                    <td colSpan={6} className="px-4 py-8 text-center text-slate-500">
                      No readers provisioned yet.
                    </td>
                  </tr>
                ) : (
                  devices.map((d) => {
                    const zoneName = zones.find((z) => z.id === d.zone_id)?.name ?? "Unassigned";
                    return (
                      <tr key={d.id}>
                        <th scope="row" className="px-4 py-3 font-semibold">
                          <div>{d.name}</div>
                          <div className="font-mono text-xs font-normal text-slate-400">
                            {d.token_prefix}…
                          </div>
                        </th>
                        <td className="px-4 py-3 text-sm">{zoneName}</td>
                        <td className="px-4 py-3 uppercase text-xs font-medium">{d.role}</td>
                        <td className="px-4 py-3">
                          <span
                            className={`rounded-full px-2.5 py-0.5 text-xs font-semibold ${
                              d.status === "active"
                                ? "bg-emerald-100 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300"
                                : "bg-rose-100 text-rose-800 dark:bg-rose-950 dark:text-rose-300"
                            }`}
                          >
                            {d.status}
                          </span>
                        </td>
                        <td className="px-4 py-3 text-xs text-slate-500 dark:text-slate-400">
                          <div>
                            {d.last_seen_at
                              ? new Date(d.last_seen_at).toLocaleString()
                              : "Never"}
                          </div>
                          <div>{d.firmware_version || ""}</div>
                        </td>
                        <td className="px-4 py-3 text-right whitespace-nowrap space-x-2">
                          {d.status === "active" && (
                            <button
                              type="button"
                              onClick={() => void handlePulse(d)}
                              title="Pulse door relay"
                              className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2 py-1 text-xs font-medium hover:bg-slate-50 dark:border-slate-700 dark:hover:bg-slate-800"
                            >
                              <DoorOpen className="h-3.5 w-3.5" />
                              <span>Pulse</span>
                            </button>
                          )}
                          {isAdmin && (
                            <>
                              <button
                                type="button"
                                onClick={() => openEditDevice(d)}
                                className="text-xs font-medium hover:underline"
                                style={{ color: "var(--accent)" }}
                              >
                                Edit
                              </button>
                              <button
                                type="button"
                                onClick={() => void handleRotateToken(d)}
                                title="Rotate device token"
                                className="inline-flex items-center gap-1 text-xs font-medium text-amber-600 hover:underline dark:text-amber-400"
                              >
                                <RotateCw className="h-3.5 w-3.5" />
                                <span>Rotate</span>
                              </button>
                              {d.status === "active" && (
                                <button
                                  type="button"
                                  onClick={() => void handleRevokeDevice(d)}
                                  className="inline-flex items-center gap-1 text-xs font-medium text-rose-600 hover:underline dark:text-rose-400"
                                >
                                  <ShieldBan className="h-3.5 w-3.5" />
                                  <span>Revoke</span>
                                </button>
                              )}
                            </>
                          )}
                        </td>
                      </tr>
                    );
                  })
                )}
              </tbody>
            </table>
          </div>
        </div>
      </section>

      {/* Create/Edit Zone Modal */}
      <ModalDialog
        open={zoneModalOpen}
        onClose={() => setZoneModalOpen(false)}
        title={
          editingZone ? `Edit ${terms.zone_singular}` : `New ${terms.zone_singular}`
        }
      >
        <form onSubmit={handleSaveZone} className="space-y-4">
          <div>
            <label htmlFor="z-name" className="mb-1 block text-sm font-medium">
              Name *
            </label>
            <input
              id="z-name"
              type="text"
              required
              value={zName}
              onChange={(e) => setZName(e.target.value)}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div>
            <label htmlFor="z-desc" className="mb-1 block text-sm font-medium">
              Description
            </label>
            <input
              id="z-desc"
              type="text"
              value={zDesc}
              onChange={(e) => setZDesc(e.target.value)}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div>
              <label htmlFor="z-mode" className="mb-1 block text-sm font-medium">
                Mode
              </label>
              <select
                id="z-mode"
                value={zMode}
                onChange={(e) => setZMode(e.target.value as ZoneMode)}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              >
                <option value="occupancy">Occupancy</option>
                <option value="attendance">Attendance</option>
                <option value="access_control">Access Control</option>
              </select>
            </div>
            <div>
              <label htmlFor="z-cap" className="mb-1 block text-sm font-medium">
                Max Capacity (optional)
              </label>
              <input
                id="z-cap"
                type="number"
                min={0}
                value={zCap}
                onChange={(e) => setZCap(e.target.value)}
                placeholder="Unlimited"
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label htmlFor="z-warn" className="mb-1 block text-sm font-medium">
                Yellow Threshold (%)
              </label>
              <input
                id="z-warn"
                type="number"
                min={0}
                max={100}
                value={zWarn}
                onChange={(e) => setZWarn(e.target.value)}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
            <div>
              <label htmlFor="z-full" className="mb-1 block text-sm font-medium">
                Red Threshold (%)
              </label>
              <input
                id="z-full"
                type="number"
                min={0}
                max={100}
                value={zFull}
                onChange={(e) => setZFull(e.target.value)}
                className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
          </div>
          <label className="inline-flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={zActive}
              onChange={(e) => setZActive(e.target.checked)}
            />
            <span>Zone is active</span>
          </label>
          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => setZoneModalOpen(false)}
              className="rounded-xl border border-slate-200 px-4 py-2 text-sm font-medium dark:border-slate-700"
            >
              Cancel
            </button>
            <button
              type="submit"
              className="rounded-xl px-4 py-2 text-sm font-semibold text-white"
              style={{ backgroundColor: "var(--accent)" }}
            >
              Save
            </button>
          </div>
        </form>
      </ModalDialog>

      {/* Zone Detail / Override / Access Rules Modal */}
      <ModalDialog
        open={detailModal !== null}
        onClose={() => setDetailModal(null)}
        title={detailModal ? `${detailModal.zone.name} — Details & Rules` : ""}
        maxWidthClass="max-w-2xl"
      >
        {detailModal && (
          <div className="space-y-6">
            {/* Kiosk URL */}
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-slate-200 bg-slate-50 p-3 dark:border-slate-800 dark:bg-slate-950">
              <div className="min-w-0 flex-1">
                <p className="text-xs font-semibold uppercase text-slate-500">
                  Kiosk Display URL (Zero-PII Token)
                </p>
                <p className="truncate font-mono text-xs">
                  {`${window.location.origin}/kiosk/${detailModal.zone.id}?token=${detailModal.zone.kiosk_token}`}
                </p>
              </div>
              <button
                type="button"
                onClick={() =>
                  void copyText(
                    `${window.location.origin}/kiosk/${detailModal.zone.id}?token=${detailModal.zone.kiosk_token}`,
                    "Kiosk URL"
                  )
                }
                className="inline-flex items-center gap-1 rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs font-medium dark:border-slate-700 dark:bg-slate-900"
              >
                <Copy className="h-3.5 w-3.5" />
                <span>Copy</span>
              </button>
            </div>

            {/* Occupancy Override */}
            <form onSubmit={handleOverride} className="space-y-2">
              <h2 className="text-xs font-semibold uppercase tracking-wider text-slate-500">
                Occupancy Override
              </h2>
              <div className="flex flex-wrap items-center gap-3">
                <input
                  type="number"
                  min={0}
                  value={overrideCount}
                  onChange={(e) => setOverrideCount(e.target.value)}
                  className="w-28 rounded-xl border border-slate-300 bg-white px-3 py-1.5 text-sm dark:border-slate-700 dark:bg-slate-950"
                />
                <label className="inline-flex items-center gap-1.5 text-xs">
                  <input
                    type="checkbox"
                    checked={clearPresence}
                    onChange={(e) => setClearPresence(e.target.checked)}
                  />
                  <span>Clear present list</span>
                </label>
                <button
                  type="submit"
                  className="rounded-xl px-3.5 py-1.5 text-xs font-semibold text-white"
                  style={{ backgroundColor: "var(--accent)" }}
                >
                  Apply Count
                </button>
              </div>
            </form>

            {/* Present Members */}
            <div>
              <h2 className="mb-2 text-xs font-semibold uppercase tracking-wider text-slate-500">
                Currently Inside ({detailModal.present_members.length})
              </h2>
              {detailModal.anonymous_mode ? (
                <p className="text-xs text-slate-500">
                  Anonymous Capacity Mode is enabled — personal identities are not stored.
                </p>
              ) : detailModal.present_members.length === 0 ? (
                <p className="text-xs text-slate-500">No tracked presence entries.</p>
              ) : (
                <div className="flex flex-wrap gap-1.5">
                  {detailModal.present_members.map((pm, idx) => (
                    <span
                      key={idx}
                      className="rounded-lg bg-slate-100 px-2.5 py-1 text-xs font-medium dark:bg-slate-800"
                    >
                      {pm.full_name ?? "Anonymous"}
                    </span>
                  ))}
                </div>
              )}
            </div>

            {/* Access Schedule Rules */}
            <div className="space-y-3 border-t border-slate-200 pt-4 dark:border-slate-800">
              <h2 className="text-xs font-semibold uppercase tracking-wider text-slate-500">
                Access Control Schedule Rules
              </h2>
              {detailModal.rules.length === 0 ? (
                <p className="text-xs text-slate-500">No access rules defined for this zone.</p>
              ) : (
                <ul className="divide-y divide-slate-200 rounded-xl border border-slate-200 dark:divide-slate-800 dark:border-slate-800">
                  {detailModal.rules.map((r) => (
                    <li
                      key={r.id}
                      className="flex items-center justify-between px-3 py-2 text-xs"
                    >
                      <div>
                        <span className="font-semibold">{r.group_name}</span> • Days:{" "}
                        {r.days_of_week} • {r.start_time}–{r.end_time} ({r.timezone})
                      </div>
                      {isAdmin && (
                        <button
                          type="button"
                          onClick={() => void handleDeleteRule(r.id)}
                          className="text-rose-600 hover:underline dark:text-rose-400"
                        >
                          Remove
                        </button>
                      )}
                    </li>
                  ))}
                </ul>
              )}

              {isAdmin && groups.length > 0 && (
                <form
                  onSubmit={handleCreateRule}
                  className="space-y-3 rounded-xl border border-slate-200 bg-slate-50 p-3 dark:border-slate-800 dark:bg-slate-950"
                >
                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                    <select
                      aria-label="Rule group"
                      value={ruleGroupId}
                      onChange={(e) => setRuleGroupId(e.target.value)}
                      className="rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
                    >
                      {groups.map((g) => (
                        <option key={g.id} value={g.id}>
                          {g.name}
                        </option>
                      ))}
                    </select>
                    <input
                      type="text"
                      value={ruleTz}
                      onChange={(e) => setRuleTz(e.target.value)}
                      placeholder="Timezone (e.g. UTC)"
                      className="rounded-lg border border-slate-300 bg-white px-2.5 py-1.5 text-xs dark:border-slate-700 dark:bg-slate-900"
                    />
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {WEEKDAYS.map((wd) => {
                      const active = ruleDays.includes(wd.id);
                      return (
                        <button
                          key={wd.id}
                          type="button"
                          onClick={() =>
                            setRuleDays((prev) =>
                              active
                                ? prev.filter((d) => d !== wd.id)
                                : [...prev, wd.id].sort()
                            )
                          }
                          className={`rounded-lg px-2 py-1 text-xs font-medium ${
                            active
                              ? "text-white"
                              : "border border-slate-300 bg-white dark:border-slate-700 dark:bg-slate-900"
                          }`}
                          style={active ? { backgroundColor: "var(--accent)" } : undefined}
                        >
                          {wd.label}
                        </button>
                      );
                    })}
                  </div>
                  <div className="flex flex-wrap items-center gap-2">
                    <input
                      type="time"
                      value={ruleStart}
                      onChange={(e) => setRuleStart(e.target.value)}
                      className="rounded-lg border border-slate-300 bg-white px-2.5 py-1 text-xs dark:border-slate-700 dark:bg-slate-900"
                    />
                    <span className="text-xs">to</span>
                    <input
                      type="time"
                      value={ruleEnd}
                      onChange={(e) => setRuleEnd(e.target.value)}
                      className="rounded-lg border border-slate-300 bg-white px-2.5 py-1 text-xs dark:border-slate-700 dark:bg-slate-900"
                    />
                    <button
                      type="submit"
                      className="ml-auto rounded-lg px-3 py-1.5 text-xs font-semibold text-white"
                      style={{ backgroundColor: "var(--accent)" }}
                    >
                      Add Rule
                    </button>
                  </div>
                </form>
              )}
            </div>
          </div>
        )}
      </ModalDialog>

      {/* Provision / Edit Device Modal */}
      <ModalDialog
        open={deviceModalOpen}
        onClose={() => setDeviceModalOpen(false)}
        title={editingDevice ? "Edit Reader" : "Provision New Reader"}
      >
        <form onSubmit={handleSaveDevice} className="space-y-4">
          <div>
            <label htmlFor="d-name" className="mb-1 block text-sm font-medium">
              Reader Name *
            </label>
            <input
              id="d-name"
              type="text"
              required
              value={dName}
              onChange={(e) => setDName(e.target.value)}
              placeholder="North Gate Reader"
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <div>
            <label htmlFor="d-zone" className="mb-1 block text-sm font-medium">
              Assigned {terms.zone_singular}
            </label>
            <select
              id="d-zone"
              value={dZoneId}
              onChange={(e) => setDZoneId(e.target.value)}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            >
              <option value="">Unassigned</option>
              {zones.map((z) => (
                <option key={z.id} value={z.id}>
                  {z.name} ({z.mode})
                </option>
              ))}
            </select>
          </div>
          <div>
            <label htmlFor="d-role" className="mb-1 block text-sm font-medium">
              Reader Role
            </label>
            <select
              id="d-role"
              value={dRole}
              onChange={(e) => setDRole(e.target.value as DeviceRole)}
              className="w-full rounded-xl border border-slate-300 bg-white px-3 py-2 text-sm dark:border-slate-700 dark:bg-slate-950"
            >
              <option value="toggle">Toggle (Entry / Exit / Clock In-Out)</option>
              <option value="in">Entry / Clock-In Only</option>
              <option value="out">Exit / Clock-Out Only</option>
              <option value="door">Door Access Controller (Relay)</option>
            </select>
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => setDeviceModalOpen(false)}
              className="rounded-xl border border-slate-200 px-4 py-2 text-sm font-medium dark:border-slate-700"
            >
              Cancel
            </button>
            <button
              type="submit"
              className="inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-sm font-semibold text-white"
              style={{ backgroundColor: "var(--accent)" }}
            >
              <KeyRound className="h-4 w-4" />
              <span>{editingDevice ? "Save" : "Generate Token"}</span>
            </button>
          </div>
        </form>
      </ModalDialog>
    </div>
  );
}
