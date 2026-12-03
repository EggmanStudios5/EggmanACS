import { useCallback, useEffect, useState } from "react";
import { Download, Filter } from "lucide-react";
import { useApp } from "../context/AppContext";
import { api, formatErrorMessage } from "../lib/api";
import type {
  AttendanceReportResponse,
  AuditLogEntry,
  MemberPublic,
  ScanLogEntry,
  ZonePublic,
} from "../types/api";

type Tab = "scans" | "attendance" | "audit";

export function ReportsPage() {
  const { user, publicSettings } = useApp();
  const terms = publicSettings.terminology;
  const isAdmin = user?.role === "admin";

  const [tab, setTab] = useState<Tab>("scans");
  const [zones, setZones] = useState<ZonePublic[]>([]);
  const [members, setMembers] = useState<MemberPublic[]>([]);
  const [fromDate, setFromDate] = useState("");
  const [toDate, setToDate] = useState("");
  const [zoneId, setZoneId] = useState("");
  const [memberId, setMemberId] = useState("");
  const [resultFilter, setResultFilter] = useState("");

  const [scanLogs, setScanLogs] = useState<ScanLogEntry[]>([]);
  const [scanTotal, setScanTotal] = useState(0);
  const [attendance, setAttendance] = useState<AttendanceReportResponse | null>(null);
  const [auditLogs, setAuditLogs] = useState<AuditLogEntry[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    void (async () => {
      try {
        const [z, m] = await Promise.all([
          api.listZones(),
          api.listMembers({ limit: 200 }),
        ]);
        setZones(z);
        setMembers(m.items);
      } catch {
        // ignore secondary filter load error
      }
    })();
  }, []);

  const loadTab = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const fromIso = fromDate ? `${fromDate}T00:00:00Z` : undefined;
      const toIso = toDate ? `${toDate}T23:59:59Z` : undefined;

      if (tab === "scans") {
        const res = await api.listScanLogs({
          from: fromIso,
          to: toIso,
          zone_id: zoneId || undefined,
          member_id: memberId || undefined,
          result: resultFilter || undefined,
          limit: 100,
        });
        setScanLogs(res.items);
        setScanTotal(res.total);
      } else if (tab === "attendance") {
        const res = await api.getAttendanceReport({
          from: fromDate || undefined,
          to: toDate || undefined,
          zone_id: zoneId || undefined,
          member_id: memberId || undefined,
        });
        setAttendance(res);
      } else if (tab === "audit" && isAdmin) {
        const res = await api.listAuditLogs({ limit: 100 });
        setAuditLogs(res.items);
      }
    } catch (err) {
      setError(formatErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [tab, fromDate, toDate, zoneId, memberId, resultFilter, isAdmin]);

  useEffect(() => {
    void loadTab();
  }, [loadTab]);

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold tracking-tight">Logs &amp; Reports</h1>
          <p className="text-sm text-slate-500 dark:text-slate-400">
            Inspect scan activity, compute attendance hours, and export CSV reports
          </p>
        </div>

        <div className="flex items-center gap-2">
          {tab === "scans" && (
            <a
              href={api.exportScanLogsCsvUrl({
                from: fromDate ? `${fromDate}T00:00:00Z` : undefined,
                to: toDate ? `${toDate}T23:59:59Z` : undefined,
                zone_id: zoneId || undefined,
                member_id: memberId || undefined,
                result: resultFilter || undefined,
              })}
              className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3.5 py-2 text-sm font-medium shadow-xs hover:bg-slate-50 dark:border-slate-800 dark:bg-slate-900 dark:hover:bg-slate-800"
            >
              <Download className="h-4 w-4" />
              <span>Export Scans CSV</span>
            </a>
          )}
          {tab === "attendance" && (
            <a
              href={api.exportAttendanceCsvUrl({
                from: fromDate || undefined,
                to: toDate || undefined,
                zone_id: zoneId || undefined,
                member_id: memberId || undefined,
              })}
              className="inline-flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3.5 py-2 text-sm font-medium shadow-xs hover:bg-slate-50 dark:border-slate-800 dark:bg-slate-900 dark:hover:bg-slate-800"
            >
              <Download className="h-4 w-4" />
              <span>Export Attendance CSV</span>
            </a>
          )}
        </div>
      </div>

      {/* Tabs */}
      <div className="flex flex-wrap gap-2 border-b border-slate-200 pb-2 dark:border-slate-800">
        {(
          [
            { id: "scans" as Tab, label: "Scan Logs" },
            { id: "attendance" as Tab, label: "Attendance Summary" },
            ...(isAdmin ? [{ id: "audit" as Tab, label: "Security Audit Log" }] : []),
          ] satisfies Array<{ id: Tab; label: string }>
        ).map((t) => {
          const active = tab === t.id;
          return (
            <button
              key={t.id}
              type="button"
              onClick={() => setTab(t.id)}
              className={`rounded-xl px-4 py-2 text-sm font-medium transition ${
                active
                  ? "text-white shadow-xs"
                  : "text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
              }`}
              style={active ? { backgroundColor: "var(--accent)" } : undefined}
            >
              {t.label}
            </button>
          );
        })}
      </div>

      {/* Filters */}
      {tab !== "audit" && (
        <div className="grid grid-cols-1 gap-3 rounded-2xl border border-slate-200 bg-white p-3.5 shadow-xs sm:grid-cols-2 lg:grid-cols-5 dark:border-slate-800 dark:bg-slate-900">
          <div className="flex items-center gap-2">
            <Filter className="h-4 w-4 shrink-0 text-slate-400" />
            <input
              type="date"
              aria-label="From date"
              value={fromDate}
              onChange={(e) => setFromDate(e.target.value)}
              className="w-full rounded-xl border border-slate-200 bg-slate-50 px-2.5 py-1.5 text-sm dark:border-slate-700 dark:bg-slate-950"
            />
          </div>
          <input
            type="date"
            aria-label="To date"
            value={toDate}
            onChange={(e) => setToDate(e.target.value)}
            className="rounded-xl border border-slate-200 bg-slate-50 px-2.5 py-1.5 text-sm dark:border-slate-700 dark:bg-slate-950"
          />
          <select
            aria-label={`Filter by ${terms.zone_singular}`}
            value={zoneId}
            onChange={(e) => setZoneId(e.target.value)}
            className="rounded-xl border border-slate-200 bg-slate-50 px-2.5 py-1.5 text-sm dark:border-slate-700 dark:bg-slate-950"
          >
            <option value="">All {terms.zone_plural.toLowerCase()}</option>
            {zones.map((z) => (
              <option key={z.id} value={z.id}>
                {z.name}
              </option>
            ))}
          </select>
          <select
            aria-label={`Filter by ${terms.member_singular}`}
            value={memberId}
            onChange={(e) => setMemberId(e.target.value)}
            className="rounded-xl border border-slate-200 bg-slate-50 px-2.5 py-1.5 text-sm dark:border-slate-700 dark:bg-slate-950"
          >
            <option value="">All {terms.member_plural.toLowerCase()}</option>
            {members.map((m) => (
              <option key={m.id} value={m.id}>
                {m.full_name}
              </option>
            ))}
          </select>
          {tab === "scans" && (
            <select
              aria-label="Filter by result"
              value={resultFilter}
              onChange={(e) => setResultFilter(e.target.value)}
              className="rounded-xl border border-slate-200 bg-slate-50 px-2.5 py-1.5 text-sm dark:border-slate-700 dark:bg-slate-950"
            >
              <option value="">All results</option>
              <option value="granted">Granted</option>
              <option value="denied">Denied</option>
            </select>
          )}
        </div>
      )}

      {error && (
        <div
          role="alert"
          className="rounded-xl border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-700 dark:border-rose-900 dark:bg-rose-950/60 dark:text-rose-300"
        >
          {error}
        </div>
      )}

      {/* Scan Logs Table */}
      {tab === "scans" && (
        <div className="overflow-hidden rounded-2xl border border-slate-200 bg-white shadow-xs dark:border-slate-800 dark:bg-slate-900">
          <div className="border-b border-slate-200 px-4 py-2.5 text-xs text-slate-500 dark:border-slate-800">
            Showing {scanLogs.length} of {scanTotal} events {loading ? "(loading...)" : ""}
          </div>
          <div tabIndex={0} role="region" aria-label="Scan logs table" className="max-h-[60vh] overflow-auto">
            <table className="w-full border-collapse text-left text-sm">
              <thead className="sticky top-0 border-b border-slate-200 bg-slate-50 text-xs font-semibold uppercase tracking-wider text-slate-500 dark:border-slate-800 dark:bg-slate-800 dark:text-slate-300">
                <tr>
                  <th scope="col" className="px-4 py-3">Time</th>
                  <th scope="col" className="px-4 py-3">{terms.member_singular}</th>
                  <th scope="col" className="px-4 py-3">{terms.zone_singular}</th>
                  <th scope="col" className="px-4 py-3">Reader</th>
                  <th scope="col" className="px-4 py-3">Action</th>
                  <th scope="col" className="px-4 py-3">Result</th>
                  <th scope="col" className="px-4 py-3">Reason</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                {scanLogs.length === 0 ? (
                  <tr>
                    <td colSpan={7} className="px-4 py-8 text-center text-slate-500">
                      No scan logs found.
                    </td>
                  </tr>
                ) : (
                  scanLogs.map((l) => (
                    <tr key={l.id}>
                      <td className="px-4 py-2.5 text-xs whitespace-nowrap">
                        {new Date(l.scanned_at).toLocaleString()}
                      </td>
                      <th scope="row" className="px-4 py-2.5 font-medium">
                        {l.member_name ?? "Anonymous / Unknown"}
                      </th>
                      <td className="px-4 py-2.5 text-xs">{l.zone_name ?? "—"}</td>
                      <td className="px-4 py-2.5 text-xs">{l.device_name ?? "—"}</td>
                      <td className="px-4 py-2.5 text-xs capitalize">
                        {l.action.replace("_", " ")}
                        {l.is_offline_sync ? " (offline sync)" : ""}
                      </td>
                      <td className="px-4 py-2.5">
                        <span
                          className={`rounded-full px-2 py-0.5 text-[11px] font-semibold uppercase ${
                            l.result === "granted"
                              ? "bg-emerald-100 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300"
                              : "bg-rose-100 text-rose-800 dark:bg-rose-950 dark:text-rose-300"
                          }`}
                        >
                          {l.result}
                        </span>
                      </td>
                      <td className="px-4 py-2.5 text-xs text-slate-500">{l.reason ?? "—"}</td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {/* Attendance Report */}
      {tab === "attendance" && attendance && (
        <div className="space-y-6">
          <div className="overflow-hidden rounded-2xl border border-slate-200 bg-white shadow-xs dark:border-slate-800 dark:bg-slate-900">
            <div className="border-b border-slate-200 px-4 py-3 text-sm font-semibold dark:border-slate-800">
              Daily Hours Summary
            </div>
            <div tabIndex={0} role="region" aria-label="Attendance daily summary" className="overflow-auto">
              <table className="w-full border-collapse text-left text-sm">
                <thead className="border-b border-slate-200 bg-slate-50 text-xs font-semibold uppercase tracking-wider text-slate-500 dark:border-slate-800 dark:bg-slate-800 dark:text-slate-300">
                  <tr>
                    <th scope="col" className="px-4 py-3">Date</th>
                    <th scope="col" className="px-4 py-3">{terms.member_singular}</th>
                    <th scope="col" className="px-4 py-3">{terms.zone_singular}</th>
                    <th scope="col" className="px-4 py-3">Sessions</th>
                    <th scope="col" className="px-4 py-3">Total Hours</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                  {attendance.daily_summaries.length === 0 ? (
                    <tr>
                      <td colSpan={5} className="px-4 py-8 text-center text-slate-500">
                        No attendance records match your filters.
                      </td>
                    </tr>
                  ) : (
                    attendance.daily_summaries.map((d, idx) => (
                      <tr key={idx}>
                        <td className="px-4 py-2.5 font-mono text-xs">{d.work_date}</td>
                        <th scope="row" className="px-4 py-2.5 font-medium">
                          {d.member_name ?? "Unknown"}
                        </th>
                        <td className="px-4 py-2.5 text-xs">{d.zone_name}</td>
                        <td className="px-4 py-2.5 text-xs">{d.sessions_count}</td>
                        <td className="px-4 py-2.5 font-semibold">{d.total_hours.toFixed(2)} h</td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>
          </div>

          <div className="overflow-hidden rounded-2xl border border-slate-200 bg-white shadow-xs dark:border-slate-800 dark:bg-slate-900">
            <div className="border-b border-slate-200 px-4 py-3 text-sm font-semibold dark:border-slate-800">
              Individual Clock-In / Clock-Out Sessions
            </div>
            <div tabIndex={0} role="region" aria-label="Attendance sessions" className="max-h-[45vh] overflow-auto">
              <table className="w-full border-collapse text-left text-sm">
                <thead className="sticky top-0 border-b border-slate-200 bg-slate-50 text-xs font-semibold uppercase tracking-wider text-slate-500 dark:border-slate-800 dark:bg-slate-800 dark:text-slate-300">
                  <tr>
                    <th scope="col" className="px-4 py-3">{terms.member_singular}</th>
                    <th scope="col" className="px-4 py-3">{terms.zone_singular}</th>
                    <th scope="col" className="px-4 py-3">Clock In</th>
                    <th scope="col" className="px-4 py-3">Clock Out</th>
                    <th scope="col" className="px-4 py-3">Duration</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                  {attendance.sessions.map((s) => (
                    <tr key={s.id}>
                      <th scope="row" className="px-4 py-2.5 font-medium">
                        {s.member_name ?? "Unknown"}
                      </th>
                      <td className="px-4 py-2.5 text-xs">{s.zone_name}</td>
                      <td className="px-4 py-2.5 text-xs">
                        {new Date(s.clock_in_at).toLocaleString()}
                      </td>
                      <td className="px-4 py-2.5 text-xs">
                        {s.clock_out_at ? new Date(s.clock_out_at).toLocaleString() : "Open"}
                      </td>
                      <td className="px-4 py-2.5 text-xs">
                        {s.duration_seconds !== null
                          ? `${Math.round(s.duration_seconds / 60)} min`
                          : "—"}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        </div>
      )}

      {/* Audit Logs */}
      {tab === "audit" && isAdmin && (
        <div className="overflow-hidden rounded-2xl border border-slate-200 bg-white shadow-xs dark:border-slate-800 dark:bg-slate-900">
          <div tabIndex={0} role="region" aria-label="Security audit log" className="max-h-[65vh] overflow-auto">
            <table className="w-full border-collapse text-left text-sm">
              <thead className="sticky top-0 border-b border-slate-200 bg-slate-50 text-xs font-semibold uppercase tracking-wider text-slate-500 dark:border-slate-800 dark:bg-slate-800 dark:text-slate-300">
                <tr>
                  <th scope="col" className="px-4 py-3">Timestamp</th>
                  <th scope="col" className="px-4 py-3">Actor</th>
                  <th scope="col" className="px-4 py-3">Action</th>
                  <th scope="col" className="px-4 py-3">Target</th>
                  <th scope="col" className="px-4 py-3">IP</th>
                  <th scope="col" className="px-4 py-3">Details</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                {auditLogs.map((a) => (
                  <tr key={a.id}>
                    <td className="px-4 py-2.5 text-xs whitespace-nowrap">
                      {new Date(a.created_at).toLocaleString()}
                    </td>
                    <th scope="row" className="px-4 py-2.5 text-xs font-semibold">
                      {a.actor_username}
                    </th>
                    <td className="px-4 py-2.5 font-mono text-xs">{a.action}</td>
                    <td className="px-4 py-2.5 text-xs">
                      {a.target_type} {a.target_id ? `(${a.target_id.slice(0, 8)})` : ""}
                    </td>
                    <td className="px-4 py-2.5 text-xs">{a.ip_address ?? "—"}</td>
                    <td className="px-4 py-2.5 font-mono text-[11px] text-slate-500">
                      {JSON.stringify(a.details)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </div>
  );
}
