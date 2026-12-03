import { useState } from "react";
import { NavLink, Outlet } from "react-router-dom";
import {
  Activity,
  Cpu,
  FileSpreadsheet,
  LogOut,
  Menu,
  Monitor,
  Moon,
  Settings,
  ShieldCheck,
  Sun,
  Users,
  X,
} from "lucide-react";
import { useApp } from "../context/AppContext";
import { getEffectiveScheme } from "../lib/theme";

export function Layout() {
  const { user, publicSettings, wsConnected, themePref, quickToggleTheme, logout } = useApp();
  const [mobileOpen, setMobileOpen] = useState(false);

  const terms = publicSettings.terminology;
  const effectiveDark = getEffectiveScheme(themePref) === "dark";

  const navItems = [
    { to: "/", label: "Dashboard", icon: Activity, show: user?.role !== "kiosk" },
    { to: "/members", label: terms.member_plural, icon: Users, show: user?.role !== "kiosk" },
    {
      to: "/zones",
      label: `${terms.zone_plural} & Devices`,
      icon: Cpu,
      show: user?.role !== "kiosk",
    },
    {
      to: "/reports",
      label: "Logs & Reports",
      icon: FileSpreadsheet,
      show: user?.role !== "kiosk",
    },
    { to: "/kiosk", label: "Kiosk Displays", icon: Monitor, show: true },
    { to: "/settings", label: "Settings", icon: Settings, show: user?.role === "admin" },
  ].filter((item) => item.show);

  const sidebarContent = (
    <div className="flex h-full flex-col justify-between">
      <div>
        <div className="flex items-center gap-3 border-b border-slate-200 px-4 py-4 dark:border-slate-800">
          {publicSettings.logo_url ? (
            <img
              src={publicSettings.logo_url}
              alt={publicSettings.org_name}
              className="h-9 w-9 rounded-lg object-contain bg-slate-100 dark:bg-slate-800"
            />
          ) : (
            <div
              className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg text-white font-bold"
              style={{ backgroundColor: "var(--accent)" }}
            >
              <ShieldCheck className="h-5 w-5" />
            </div>
          )}
          <div className="min-w-0">
            <p className="truncate text-sm font-semibold">{publicSettings.org_name}</p>
            <p className="flex items-center gap-1.5 text-xs text-slate-500 dark:text-slate-400">
              <span
                className={`inline-block h-2 w-2 rounded-full ${
                  wsConnected ? "bg-emerald-500" : "bg-amber-500"
                }`}
              />
              {wsConnected ? "Live connected" : "Reconnecting"}
            </p>
          </div>
        </div>

        <nav aria-label="Main navigation" className="space-y-1 px-3 py-4">
          {navItems.map((item) => {
            const Icon = item.icon;
            return (
              <NavLink
                key={item.to}
                to={item.to}
                end={item.to === "/"}
                onClick={() => setMobileOpen(false)}
                className={({ isActive }) =>
                  `flex items-center gap-3 rounded-xl px-3 py-2.5 text-sm font-medium transition ${
                    isActive
                      ? "text-white shadow-sm"
                      : "text-slate-600 hover:bg-slate-100 hover:text-slate-900 dark:text-slate-300 dark:hover:bg-slate-800 dark:hover:text-white"
                  }`
                }
                style={({ isActive }) =>
                  isActive ? { backgroundColor: "var(--accent)" } : undefined
                }
              >
                <Icon className="h-4 w-4 shrink-0" />
                <span className="truncate">{item.label}</span>
              </NavLink>
            );
          })}
        </nav>
      </div>

      <div className="space-y-2 border-t border-slate-200 p-3 dark:border-slate-800">
        <button
          type="button"
          onClick={quickToggleTheme}
          className="flex w-full items-center justify-between rounded-xl px-3 py-2 text-sm text-slate-600 transition hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
        >
          <span className="flex items-center gap-2">
            {effectiveDark ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
            <span>{effectiveDark ? "Light mode" : "Dark mode"}</span>
          </span>
          <span className="text-xs text-slate-400 capitalize">{themePref}</span>
        </button>

        {user && (
          <div className="flex items-center justify-between rounded-xl bg-slate-100 px-3 py-2 dark:bg-slate-800/80">
            <div className="min-w-0">
              <p className="truncate text-xs font-semibold">{user.display_name}</p>
              <p className="truncate text-[11px] uppercase tracking-wider text-slate-500 dark:text-slate-400">
                {user.role}
              </p>
            </div>
            <button
              type="button"
              onClick={() => void logout()}
              title="Sign out"
              aria-label="Sign out"
              className="rounded-lg p-1.5 text-slate-500 transition hover:bg-slate-200 hover:text-slate-900 dark:text-slate-400 dark:hover:bg-slate-700 dark:hover:text-white"
            >
              <LogOut className="h-4 w-4" />
            </button>
          </div>
        )}
      </div>
    </div>
  );

  return (
    <div className="flex min-h-screen bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
      {/* Desktop Sidebar */}
      <aside className="hidden w-64 shrink-0 border-r border-slate-200 bg-white lg:block dark:border-slate-800 dark:bg-slate-900">
        <div className="sticky top-0 h-screen">{sidebarContent}</div>
      </aside>

      {/* Mobile Header & Drawer */}
      <div className="flex min-w-0 flex-1 flex-col">
        <header className="sticky top-0 z-30 flex items-center justify-between border-b border-slate-200 bg-white/95 px-4 py-3 backdrop-blur lg:hidden dark:border-slate-800 dark:bg-slate-900/95">
          <div className="flex items-center gap-2.5 min-w-0">
            <button
              type="button"
              onClick={() => setMobileOpen(true)}
              aria-label="Open navigation menu"
              className="rounded-lg p-1.5 text-slate-600 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
            >
              <Menu className="h-5 w-5" />
            </button>
            <span className="truncate font-semibold">{publicSettings.org_name}</span>
          </div>
          <span
            className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-xs font-medium ${
              wsConnected
                ? "bg-emerald-100 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300"
                : "bg-amber-100 text-amber-800 dark:bg-amber-950 dark:text-amber-300"
            }`}
          >
            <span
              className={`h-1.5 w-1.5 rounded-full ${
                wsConnected ? "bg-emerald-500" : "bg-amber-500"
              }`}
            />
            {wsConnected ? "Live" : "Offline"}
          </span>
        </header>

        {mobileOpen && (
          <div className="fixed inset-0 z-40 flex lg:hidden">
            <div
              className="fixed inset-0 bg-slate-950/50"
              onClick={() => setMobileOpen(false)}
              aria-hidden="true"
            />
            <div className="relative z-50 w-68 max-w-[85vw] bg-white shadow-xl dark:bg-slate-900">
              <button
                type="button"
                onClick={() => setMobileOpen(false)}
                aria-label="Close navigation menu"
                className="absolute right-3 top-3 rounded-lg p-1.5 text-slate-500 hover:bg-slate-100 dark:hover:bg-slate-800"
              >
                <X className="h-5 w-5" />
              </button>
              {sidebarContent}
            </div>
          </div>
        )}

        <main className="mx-auto w-full max-w-7xl flex-1 p-4 sm:p-6">
          <Outlet />
        </main>
      </div>
    </div>
  );
}
