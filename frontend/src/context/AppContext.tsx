import React, { createContext, useCallback, useContext, useEffect, useState } from "react";
import { api } from "../lib/api";
import {
  applyThemePreference,
  getStoredThemePreference,
  toggleThemeQuick,
  type ThemePreference,
} from "../lib/theme";
import type {
  AppSettings,
  EnrollmentCapturePayload,
  PublicSettings,
  ScanBroadcastPayload,
  UserPublic,
  WsEvent,
  ZoneOccupancyPayload,
} from "../types/api";

const DEFAULT_PUBLIC_SETTINGS: PublicSettings = {
  org_name: "Eggman Access",
  logo_url: null,
  accent_color: "#2563eb",
  terminology: {
    member_singular: "Member",
    member_plural: "Members",
    zone_singular: "Zone",
    zone_plural: "Zones",
    card_singular: "Card",
    card_plural: "Cards",
    group_singular: "Group",
    group_plural: "Groups",
  },
};

interface AppContextValue {
  loading: boolean;
  setupRequired: boolean;
  user: UserPublic | null;
  publicSettings: PublicSettings;
  fullSettings: AppSettings | null;
  themePref: ThemePreference;
  wsConnected: boolean;
  liveScans: ScanBroadcastPayload[];
  zoneUpdates: Record<string, ZoneOccupancyPayload>;
  lastEnrollmentCapture: EnrollmentCapturePayload | null;
  clearLastEnrollmentCapture: () => void;
  setThemePref: (pref: ThemePreference) => void;
  quickToggleTheme: () => void;
  refreshAuthAndSettings: () => Promise<void>;
  logout: () => Promise<void>;
}

const AppContext = createContext<AppContextValue | null>(null);

export function AppProvider({ children }: { children: React.ReactNode }) {
  const [loading, setLoading] = useState(true);
  const [setupRequired, setSetupRequired] = useState(false);
  const [user, setUser] = useState<UserPublic | null>(null);
  const [publicSettings, setPublicSettings] = useState<PublicSettings>(DEFAULT_PUBLIC_SETTINGS);
  const [fullSettings, setFullSettings] = useState<AppSettings | null>(null);
  const [themePref, setThemePrefState] = useState<ThemePreference>(() =>
    getStoredThemePreference()
  );
  const [wsConnected, setWsConnected] = useState(false);
  const [liveScans, setLiveScans] = useState<ScanBroadcastPayload[]>([]);
  const [zoneUpdates, setZoneUpdates] = useState<Record<string, ZoneOccupancyPayload>>({});
  const [lastEnrollmentCapture, setLastEnrollmentCapture] =
    useState<EnrollmentCapturePayload | null>(null);

  const applyBranding = useCallback((settings: PublicSettings) => {
    document.title = settings.org_name || "Eggman Access";
    document.documentElement.style.setProperty("--accent", settings.accent_color || "#2563eb");
  }, []);

  const refreshAuthAndSettings = useCallback(async () => {
    try {
      const [status, pub] = await Promise.all([api.authStatus(), api.getPublicSettings()]);
      setSetupRequired(status.setup_required);
      setUser(status.user);
      setPublicSettings(pub);
      applyBranding(pub);

      if (status.user && (status.user.role === "admin" || status.user.role === "operator")) {
        try {
          const full = await api.getSettings();
          setFullSettings(full);
          setPublicSettings({
            org_name: full.org_name,
            logo_url: full.logo_url,
            accent_color: full.accent_color,
            terminology: full.terminology,
          });
          applyBranding(full);
        } catch {
          setFullSettings(null);
        }
      } else {
        setFullSettings(null);
      }
    } catch {
      // keep defaults if unreachable
    } finally {
      setLoading(false);
    }
  }, [applyBranding]);

  useEffect(() => {
    void refreshAuthAndSettings();
  }, [refreshAuthAndSettings]);

  // Keep theme synced across tabs
  useEffect(() => {
    const onStorage = (e: StorageEvent) => {
      if (e.key === "color-scheme") {
        const pref = getStoredThemePreference();
        setThemePrefState(pref);
        applyThemePreference(pref);
      }
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, []);

  // Authenticated WebSocket listener
  useEffect(() => {
    if (!user) {
      setWsConnected(false);
      return;
    }

    let closed = false;
    let ws: WebSocket | null = null;
    let retryTimer: number | null = null;

    const connect = () => {
      if (closed) return;
      const proto = window.location.protocol === "https:" ? "wss:" : "ws:";
      ws = new WebSocket(`${proto}//${window.location.host}/api/v1/ws`);

      ws.onopen = () => {
        if (!closed) setWsConnected(true);
      };

      ws.onclose = () => {
        if (closed) return;
        setWsConnected(false);
        retryTimer = window.setTimeout(connect, 2500);
      };

      ws.onmessage = (msg) => {
        try {
          const ev = JSON.parse(msg.data) as WsEvent;
          if (ev.type === "scan_event") {
            setLiveScans((prev) => [ev.data, ...prev].slice(0, 50));
          } else if (ev.type === "zone_occupancy_changed") {
            setZoneUpdates((prev) => ({ ...prev, [ev.data.zone_id]: ev.data }));
          } else if (ev.type === "enrollment_captured") {
            setLastEnrollmentCapture(ev.data);
          }
        } catch {
          // ignore malformed messages
        }
      };
    };

    connect();

    return () => {
      closed = true;
      if (retryTimer !== null) window.clearTimeout(retryTimer);
      if (ws) ws.close();
    };
  }, [user]);

  const setThemePref = useCallback((pref: ThemePreference) => {
    applyThemePreference(pref);
    setThemePrefState(pref);
  }, []);

  const quickToggleTheme = useCallback(() => {
    setThemePrefState((prev) => toggleThemeQuick(prev));
  }, []);

  const logout = useCallback(async () => {
    await api.logout();
    setUser(null);
    setFullSettings(null);
    setLiveScans([]);
  }, []);

  const clearLastEnrollmentCapture = useCallback(() => {
    setLastEnrollmentCapture(null);
  }, []);

  return (
    <AppContext.Provider
      value={{
        loading,
        setupRequired,
        user,
        publicSettings,
        fullSettings,
        themePref,
        wsConnected,
        liveScans,
        zoneUpdates,
        lastEnrollmentCapture,
        clearLastEnrollmentCapture,
        setThemePref,
        quickToggleTheme,
        refreshAuthAndSettings,
        logout,
      }}
    >
      {children}
    </AppContext.Provider>
  );
}

export function useApp(): AppContextValue {
  const ctx = useContext(AppContext);
  if (!ctx) {
    throw new Error("useApp must be used inside AppProvider");
  }
  return ctx;
}
