import { useCallback, useEffect, useMemo, useState } from "react";
import { Link } from "react-router-dom";
import {
  Activity,
  Cpu,
  DoorOpen,
  ExternalLink,
  RefreshCw,
  ShieldAlert,
  Users,
} from "lucide-react";
import { useApp } from "../context/AppContext";
import { api, formatErrorMessage } from "../lib/api";
import type { DevicePublic, ScanLogEntry, TrafficLight, ZonePublic } from "../types/api";

function isDeviceOnline(lastSeenAt: string | null): boolean {
  if (!lastSeenAt) return false;
  const ts = Date.parse(lastSeenAt);
  if (Number.isNaN(ts)) return false;
  return Date.now() - ts < 180_000;
}

function trafficColorClasses(status: TrafficLight): string {
  switch (status) {
    case "red":
      return "bg-rose-500 text-rose-700 dark:text-rose-300";
    case "yellow":
      return "bg-amber-500 text-amber-700 dark:text-amber-300";
    default:
      return "bg-emerald-500 text-emerald-700 dark:text-emerald-300";
  }
}

export function DashboardPage() {
  const { publicSettings, liveScans, zoneUpdates } = useApp();
  const terms = publicSettings.terminology;

  const [zones, setZones] = useState<ZonePublic[]>([]);
  const [devices, setDevices] = useState<DevicePublic[]>([]);
  const [recentLogs, setRecentLogs] = useState<ScanLogEntry[]>([]);
  const [memberCount, setMemberCount] = useState<number>(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [pulseNotice, setPulseNotice] = useState<string | null>(null);

  const loadData = useCallback(async () => {
    setError(null);
    try {
      const [z, d, logs, mem] = await Promise.all([
        api.listZones(),
        api.listDevices(),
        api.listScanLogs({ limit: 20 }),
        api.listMembers({ limit: 1 }),
      ]);
      setZones(z);
      setDevices(d);
      setRecentLogs(logs.items);
      setMemberCount(mem.total);
    } catch (err) {
      setError(formatErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadData();
  }, [loadData]);

  // Merge live WebSocket occupancy updates onto loaded zones
  const mergedZones = useMemo(() => {
    return zones.map((z) => {
      const live = zoneUpdates[z.id];
      if (!live) return z;
      return {
        ...z,
        current_occupancy: live.current_occupancy,
        max_capacity: live.max_capacity,
        traffic_light: live.status,
      };
    });
  }, [zones, zoneUpdates]);

  // Merge live WebSocket scans + initial recent logs without duplicates
  const feedItems = useMemo(() => {
    const seen = new Set<string>();
    const combined: Array<{
      id: string;
      zone_name: string | null;
      device_name: string | null;
      member_name: string | null;
      uid_hint: string | null;
      action: string;
      result: string;
      reason: string | null;
      scanned_at: string;
    }> = [];

    for (const ev of liveScans) {
      if (seen.has(ev.id)) continue;
      seen.add(ev.id);
      combined.push({
        id: ev.id,
        zone_name: ev.zone_name,
        device_name: ev.device_name,
        member_name: ev.member_name,
        uid_hint: ev.uid_masked,
        action: ev.action,
        result: ev.result,
        reason: ev.reason,
        scanned_at: ev.scanned_at,
      });
    }
    for (const log of recentLogs) {
      if (seen.has(log.id)) continue;
      seen.add(log.id);
      combined.push({
        id: log.id,
        zone_name: log.zone_name,
        device_name: log.device_name,
        member_name: log.member_name,
        uid_hint: log.uid_hash_short,
        action: log.action,
        result: log.result,
        reason: log.reason,
        scanned_at: log.scanned_at,
      });
    }
    return combined.slice(0, 25);
  }, [liveScans, recentLogs]);

  const totalOccupancy = mergedZones.reduce((acc, z) => acc + z.current_occupancy, 0);
  const activeDevices = devices.filter((d) => d.status === "active");
  const onlineDevicesCount = activeDevices.filter((d) => isDeviceOnline(d.last_seen_at)).length;

  const handlePulse = async (dev: DevicePublic) => {
    try {
      await api.pulseDoor(dev.id, 3000);
      setPulseNotice(`Relay pulse queued for ${dev.name}`);
      window.setTimeout(() => setPulseNotice(null), 4000);
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  };

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">Live Dashboard</h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            Real-time {terms.zone_singular.toLowerCase()} occupancy, reader health &amp; scan stream
          </p>
        </div>
        <button
          type="button"
          onClick={() => void loadData()}
          className="inline-flex items-center gap-2 rounded-xl border border-slate-200 bg-white px-3.5 py-2 text-sm font-medium shadow-xs transition hover:bg-slate-50 dark:border-slate-800 dark:bg-slate-900 dark:hover:bg-slate-800"
        >
          <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
          <span>Refresh</span>
        </button>
      </div>

      {error && (
        <div
          role="alert"
          className="rounded-xl border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-700 dark:border-rose-900 dark:bg-rose-950/60 dark:text-rose-300"
        >
          {error}
        </div>
      )}

      {pulseNotice && (
        <div className="rounded-xl border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-700 dark:border-emerald-900 dark:bg-emerald-950/60 dark:text-emerald-300">
          {pulseNotice}
        </div>
      )}

      {/* KPI Cards */}
      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
        <div className="rounded-2xl border border-slate-200 bg-white p-5 shadow-xs dark:border-slate-800 dark:bg-slate-900">
          <div className="flex items-center justify-between text-slate-500 dark:text-slate-400">
            <span className="text-xs font-medium uppercase tracking-wider">Current Occupancy</span>
            <Activity className="h-4 w-4" />
          </div>
          <p className="mt-2 text-3xl font-bold">{totalOccupancy}</p>
          <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
            Across {mergedZones.length} {terms.zone_plural.toLowerCase()}
          </p>
        </div>

        <div className="rounded-2xl border border-slate-200 bg-white p-5 shadow-xs dark:border-slate-800 dark:bg-slate-900">
          <div className="flex items-center justify-between text-slate-500 dark:text-slate-400">
            <span className="text-xs font-medium uppercase tracking-wider">
              Total {terms.member_plural}
            </span>
            <Users className="h-4 w-4" />
          </div>
          <p className="mt-2 text-3xl font-bold">{memberCount}</p>
          <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
            Enrolled in directory
          </p>
        </div>

        <div className="rounded-2xl border border-slate-200 bg-white p-5 shadow-xs dark:border-slate-800 dark:bg-slate-900">
          <div className="flex items-center justify-between text-slate-500 dark:text-slate-400">
            <span className="text-xs font-medium uppercase tracking-wider">Readers Online</span>
            <Cpu className="h-4 w-4" />
          </div>
          <p className="mt-2 text-3xl font-bold">
            {onlineDevicesCount} / {activeDevices.length}
          </p>
          <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
            Heartbeat within 3 min
          </p>
        </div>

        <div className="rounded-2xl border border-slate-200 bg-white p-5 shadow-xs dark:border-slate-800 dark:bg-slate-900">
          <div className="flex items-center justify-between text-slate-500 dark:text-slate-400">
            <span className="text-xs font-medium uppercase tracking-wider">Recent Denials</span>
            <ShieldAlert className="h-4 w-4" />
          </div>
          <p className="mt-2 text-3xl font-bold">
            {feedItems.filter((i) => i.result === "denied").length}
          </p>
          <p className="mt-1 text-xs text-slate-500 dark:text-slate-400">
            In latest {feedItems.length} scans
          </p>
        </div>
      </div>

      <div className="grid grid-cols-1 gap-6 lg:grid-cols-3">
        {/* Zone Occupancy Bars */}
        <section className="space-y-4 lg:col-span-2">
          <div className="flex items-center justify-between">
            <h2 className="text-base font-semibold">{terms.zone_plural} Overview</h2>
            <Link
              to="/zones"
              className="text-xs font-medium hover:underline"
              style={{ color: "var(--accent)" }}
            >
              Manage {terms.zone_plural.toLowerCase()}
            </Link>
          </div>

          {mergedZones.length === 0 ? (
            <div className="rounded-2xl border border-dashed border-slate-300 bg-white p-8 text-center text-sm text-slate-500 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-400">
              No {terms.zone_plural.toLowerCase()} configured yet. Create one in{" "}
              <Link to="/zones" className="font-medium underline">
                {terms.zone_plural} &amp; Devices
              </Link>
              .
            </div>
          ) : (
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              {mergedZones.map((zone) => {
                const cap = zone.max_capacity;
                const pct =
                  cap && cap > 0 ? Math.min(100, Math.round((zone.current_occupancy / cap) * 100)) : 0;
                const badgeColor = trafficColorClasses(zone.traffic_light);
                const barBg = badgeColor.split(" ")[0];

                return (
                  <div
                    key={zone.id}
                    className="rounded-2xl border border-slate-200 bg-white p-4 shadow-xs dark:border-slate-800 dark:bg-slate-900"
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div>
                        <h3 className="font-semibold">{zone.name}</h3>
                        <p className="text-xs capitalize text-slate-500 dark:text-slate-400">
                          {zone.mode.replace("_", " ")} • {zone.device_count} reader(s)
                        </p>
                      </div>
                      <Link
                        to={`/kiosk/${zone.id}?token=${encodeURIComponent(zone.kiosk_token)}`}
                        target="_blank"
                        rel="noopener noreferrer"
                        title="Open Kiosk Display"
                        className="inline-flex items-center gap-1 rounded-lg border border-slate-200 px-2 py-1 text-xs font-medium text-slate-600 hover:bg-slate-50 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
                      >
                        <span>Kiosk</span>
                        <ExternalLink className="h-3 w-3" />
                      </Link>
                    </div>

                    <div className="mt-4 flex items-baseline justify-between">
                      <span className="text-2xl font-bold tabular-nums">
                        {zone.current_occupancy}
                        {cap !== null && (
                          <span className="text-sm font-normal text-slate-500 dark:text-slate-400">
                            {" "}
                            / {cap}
                          </span>
                        )}
                      </span>
                      <span className={`text-xs font-semibold uppercase ${badgeColor.replace(/bg-\S+/, "")}`}>
                        {zone.traffic_light}
                      </span>
                    </div>

                    {cap !== null && cap > 0 && (
                      <div className="mt-2 h-2.5 w-full overflow-hidden rounded-full bg-slate-100 dark:bg-slate-800">
                        <div
                          className={`h-full rounded-full transition-all duration-300 ${barBg}`}
                          style={{ width: `${pct}%` }}
                        />
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}

          {/* Reader Status List */}
          <div className="pt-2">
            <h2 className="mb-3 text-base font-semibold">Hardware Readers</h2>
            {devices.length === 0 ? (
              <div className="rounded-2xl border border-dashed border-slate-300 bg-white p-6 text-center text-sm text-slate-500 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-400">
                No readers provisioned yet.
              </div>
            ) : (
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                {devices.map((dev) => {
                  const online = dev.status === "active" && isDeviceOnline(dev.last_seen_at);
                  const zoneName = zones.find((z) => z.id === dev.zone_id)?.name ?? "Unassigned";
                  return (
                    <div
                      key={dev.id}
                      className="flex items-center justify-between gap-3 rounded-2xl border border-slate-200 bg-white p-3.5 shadow-xs dark:border-slate-800 dark:bg-slate-900"
                    >
                      <div className="min-w-0">
                        <div className="flex items-center gap-2">
                          <span
                            className={`h-2.5 w-2.5 shrink-0 rounded-full ${
                              dev.status === "revoked"
                                ? "bg-slate-400"
                                : online
                                  ? "bg-emerald-500"
                                  : "bg-rose-500"
                            }`}
                          />
                          <p className="truncate text-sm font-semibold">{dev.name}</p>
                        </div>
                        <p className="mt-0.5 truncate text-xs text-slate-500 dark:text-slate-400">
                          {zoneName} • {dev.role.toUpperCase()} •{" "}
                          {dev.status === "revoked"
                            ? "Revoked"
                            : online
                              ? "Online"
                              : "Offline"}
                        </p>
                      </div>

                      {dev.status === "active" && dev.role === "door" && (
                        <button
                          type="button"
                          onClick={() => void handlePulse(dev)}
                          className="inline-flex shrink-0 items-center gap-1 rounded-lg border border-slate-200 px-2.5 py-1.5 text-xs font-medium hover:bg-slate-50 dark:border-slate-700 dark:hover:bg-slate-800"
                        >
                          <DoorOpen className="h-3.5 w-3.5" />
                          <span>Pulse</span>
                        </button>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        </section>

        {/* Live Scan Feed */}
        <section className="flex flex-col rounded-2xl border border-slate-200 bg-white shadow-xs dark:border-slate-800 dark:bg-slate-900">
          <div className="flex items-center justify-between border-b border-slate-200 px-4 py-3.5 dark:border-slate-800">
            <h2 className="text-base font-semibold">Live Event Feed</h2>
            <Link
              to="/reports"
              className="text-xs font-medium hover:underline"
              style={{ color: "var(--accent)" }}
            >
              View all
            </Link>
          </div>
          <div className="max-h-[34rem] divide-y divide-slate-100 overflow-y-auto dark:divide-slate-800/70">
            {feedItems.length === 0 ? (
              <p className="p-6 text-center text-sm text-slate-500 dark:text-slate-400">
                Waiting for card scans...
              </p>
            ) : (
              feedItems.map((item) => (
                <div key={item.id} className="flex items-start justify-between gap-3 px-4 py-3">
                  <div className="min-w-0">
                    <p className="truncate text-sm font-medium">
                      {item.member_name ?? "Anonymous / Unknown"}
                    </p>
                    <p className="truncate text-xs text-slate-500 dark:text-slate-400">
                      {item.zone_name ?? "No zone"} • {item.device_name ?? "Reader"} •{" "}
                      {item.action.replace("_", " ")}
                    </p>
                    {item.reason && (
                      <p className="mt-0.5 text-xs text-rose-600 dark:text-rose-400">
                        {item.reason}
                      </p>
                    )}
                  </div>
                  <div className="shrink-0 text-right">
                    <span
                      className={`inline-block rounded-full px-2 py-0.5 text-[11px] font-semibold uppercase ${
                        item.result === "granted"
                          ? "bg-emerald-100 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300"
                          : "bg-rose-100 text-rose-800 dark:bg-rose-950 dark:text-rose-300"
                      }`}
                    >
                      {item.result}
                    </span>
                    <p className="mt-1 text-[11px] text-slate-400">
                      {new Date(item.scanned_at).toLocaleTimeString()}
                    </p>
                  </div>
                </div>
              ))
            )}
          </div>
        </section>
      </div>
    </div>
  );
}
