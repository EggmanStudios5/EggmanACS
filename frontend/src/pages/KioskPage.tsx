import { useCallback, useEffect, useState } from "react";
import { Link, useParams, useSearchParams } from "react-router-dom";
import { Monitor, ShieldCheck } from "lucide-react";
import { useApp } from "../context/AppContext";
import { api, formatErrorMessage } from "../lib/api";
import type { KioskZoneView, TrafficLight, WsEvent } from "../types/api";

function statusStyles(status: TrafficLight): {
  bg: string;
  bar: string;
  label: string;
} {
  switch (status) {
    case "red":
      return {
        bg: "bg-rose-600 text-white",
        bar: "bg-rose-500",
        label: "FULL / AT CAPACITY",
      };
    case "yellow":
      return {
        bg: "bg-amber-500 text-slate-950",
        bar: "bg-amber-400",
        label: "BUSY / NEAR CAPACITY",
      };
    default:
      return {
        bg: "bg-emerald-500 text-slate-950",
        bar: "bg-emerald-400",
        label: "OPEN / AVAILABLE",
      };
  }
}

export function KioskIndexPage() {
  const { publicSettings } = useApp();
  const [zones, setZones] = useState<KioskZoneView[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    void (async () => {
      try {
        setZones(await api.listKioskZones());
      } catch (err) {
        setError(formatErrorMessage(err));
      }
    })();
  }, []);

  return (
    <div className="space-y-5">
      <div>
        <h1 className="text-2xl font-bold tracking-tight">Kiosk Displays</h1>
        <p className="text-sm text-slate-500 dark:text-slate-400">
          Select a {publicSettings.terminology.zone_singular.toLowerCase()} to launch its full-screen,
          zero-chrome occupancy monitor
        </p>
      </div>

      {error && (
        <div role="alert" className="rounded-xl bg-rose-50 p-3 text-sm text-rose-700 dark:bg-rose-950/60 dark:text-rose-300">
          {error}
        </div>
      )}

      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
        {zones.map((z) => {
          const st = statusStyles(z.status);
          return (
            <Link
              key={z.zone_id}
              to={`/kiosk/${z.zone_id}`}
              className="group rounded-2xl border border-slate-200 bg-white p-5 shadow-xs transition hover:border-blue-400 dark:border-slate-800 dark:bg-slate-900"
            >
              <div className="flex items-center justify-between">
                <h2 className="font-semibold">{z.zone_name}</h2>
                <Monitor className="h-4 w-4 text-slate-400 group-hover:text-blue-500" />
              </div>
              <p className="mt-3 text-3xl font-bold tabular-nums">
                {z.current_occupancy}
                {z.max_capacity !== null && (
                  <span className="text-base font-normal text-slate-500"> / {z.max_capacity}</span>
                )}
              </p>
              <span className={`mt-3 inline-block rounded-full px-2.5 py-0.5 text-xs font-bold ${st.bg}`}>
                {st.label}
              </span>
            </Link>
          );
        })}
      </div>
    </div>
  );
}

export function KioskDisplayPage() {
  const { zoneId } = useParams<{ zoneId: string }>();
  const [searchParams] = useSearchParams();
  const token = searchParams.get("token") ?? undefined;

  const [view, setView] = useState<KioskZoneView | null>(null);
  const [wsLive, setWsLive] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const fetchSnapshot = useCallback(async () => {
    if (!zoneId) return;
    try {
      const data = await api.getKioskZone(zoneId, token);
      setView(data);
      setError(null);
      document.title = `${data.zone_name} — ${data.org_name}`;
    } catch (err) {
      setError(formatErrorMessage(err));
    }
  }, [zoneId, token]);

  useEffect(() => {
    void fetchSnapshot();
  }, [fetchSnapshot]);

  useEffect(() => {
    if (!zoneId) return;
    let closed = false;
    let ws: WebSocket | null = null;
    let retryTimer: number | null = null;

    const connect = () => {
      if (closed) return;
      const proto = window.location.protocol === "https:" ? "wss:" : "ws:";
      const qs = token ? `?token=${encodeURIComponent(token)}` : "";
      ws = new WebSocket(`${proto}//${window.location.host}/api/v1/kiosk/ws/${zoneId}${qs}`);

      ws.onopen = () => {
        if (!closed) setWsLive(true);
      };

      ws.onclose = () => {
        if (closed) return;
        setWsLive(false);
        retryTimer = window.setTimeout(connect, 3000);
      };

      ws.onmessage = (msg) => {
        try {
          const ev = JSON.parse(msg.data) as WsEvent;
          if (ev.type === "zone_occupancy_changed" && ev.data.zone_id === zoneId) {
            setView((prev) =>
              prev
                ? {
                    ...prev,
                    current_occupancy: ev.data.current_occupancy,
                    max_capacity: ev.data.max_capacity,
                    status: ev.data.status,
                    updated_at: ev.data.updated_at,
                  }
                : prev
            );
          }
        } catch {
          // ignore
        }
      };
    };

    connect();
    const pollTimer = window.setInterval(() => {
      void fetchSnapshot();
    }, 30_000);

    return () => {
      closed = true;
      window.clearInterval(pollTimer);
      if (retryTimer !== null) window.clearTimeout(retryTimer);
      if (ws) ws.close();
    };
  }, [zoneId, token, fetchSnapshot]);

  if (error) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-slate-950 p-6 text-white">
        <div className="max-w-md rounded-2xl border border-rose-800 bg-rose-950/60 p-6 text-center">
          <h1 className="text-xl font-bold">Kiosk Display Unavailable</h1>
          <p className="mt-2 text-sm text-rose-200">{error}</p>
        </div>
      </div>
    );
  }

  if (!view) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-slate-950 text-slate-300">
        Loading display...
      </div>
    );
  }

  const st = statusStyles(view.status);
  const cap = view.max_capacity;
  const pct = cap && cap > 0 ? Math.min(100, Math.round((view.current_occupancy / cap) * 100)) : 0;

  return (
    <div className="flex min-h-screen flex-col justify-between bg-slate-950 p-6 text-white sm:p-10">
      {/* Top branding bar */}
      <header className="flex items-center justify-between gap-4">
        <div className="flex items-center gap-3">
          {view.logo_url ? (
            <img
              src={view.logo_url}
              alt={view.org_name}
              className="h-11 w-11 rounded-xl bg-white/10 object-contain p-1"
            />
          ) : (
            <div
              className="flex h-11 w-11 items-center justify-center rounded-xl text-white"
              style={{ backgroundColor: view.accent_color }}
            >
              <ShieldCheck className="h-6 w-6" />
            </div>
          )}
          <div>
            <p className="text-sm font-medium text-slate-400">{view.org_name}</p>
            <p className="text-xs uppercase tracking-widest text-slate-500">
              {view.zone_label} Monitor
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2 rounded-full bg-slate-900 px-3.5 py-1.5 text-xs font-medium text-slate-300">
          <span
            className={`h-2.5 w-2.5 rounded-full ${wsLive ? "bg-emerald-400" : "bg-amber-400"}`}
          />
          <span>{wsLive ? "LIVE" : "SYNCING"}</span>
        </div>
      </header>

      {/* Center High-Contrast Counter */}
      <main className="my-auto flex flex-col items-center text-center">
        <h1 className="text-3xl font-bold tracking-tight sm:text-5xl">{view.zone_name}</h1>

        <div className={`mt-6 rounded-full px-6 py-2 text-sm font-extrabold tracking-wider sm:text-base ${st.bg}`}>
          {st.label}
        </div>

        <div className="mt-8 flex items-baseline justify-center gap-3 font-bold tabular-nums">
          <span className="text-7xl sm:text-9xl">{view.current_occupancy}</span>
          {cap !== null && (
            <span className="text-3xl text-slate-400 sm:text-5xl">/ {cap}</span>
          )}
        </div>

        {cap !== null && cap > 0 && (
          <div className="mt-8 w-full max-w-2xl">
            <div className="h-6 w-full overflow-hidden rounded-full bg-slate-800">
              <div
                className={`h-full rounded-full transition-all duration-500 ${st.bar}`}
                style={{ width: `${pct}%` }}
              />
            </div>
            <p className="mt-2 text-sm text-slate-400">{pct}% occupied</p>
          </div>
        )}
      </main>

      <footer className="flex items-center justify-between text-xs text-slate-500">
        <span>Updated {new Date(view.updated_at).toLocaleTimeString()}</span>
        <span>Zero-PII Kiosk Mode</span>
      </footer>
    </div>
  );
}
