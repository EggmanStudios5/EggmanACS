import { BrowserRouter, Navigate, Route, Routes } from "react-router-dom";
import { Layout } from "./components/Layout";
import { AppProvider, useApp } from "./context/AppContext";
import { DashboardPage } from "./pages/DashboardPage";
import { KioskDisplayPage, KioskIndexPage } from "./pages/KioskPage";
import { LoginPage } from "./pages/LoginPage";
import { MembersPage } from "./pages/MembersPage";
import { ReportsPage } from "./pages/ReportsPage";
import { SettingsPage } from "./pages/SettingsPage";
import { ZonesDevicesPage } from "./pages/ZonesDevicesPage";

function AppRoutes() {
  const { loading, user } = useApp();

  if (loading) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-slate-50 text-sm text-slate-500 dark:bg-slate-950 dark:text-slate-400">
        Loading Eggman Access...
      </div>
    );
  }

  return (
    <Routes>
      {/* Full-screen zero-chrome Kiosk Display supports ?token= without web login */}
      <Route path="/kiosk/:zoneId" element={<KioskDisplayPage />} />

      {!user ? (
        <Route path="*" element={<LoginPage />} />
      ) : (
        <Route element={<Layout />}>
          <Route
            path="/"
            element={
              user.role === "kiosk" ? <Navigate to="/kiosk" replace /> : <DashboardPage />
            }
          />
          <Route
            path="/members"
            element={
              user.role === "kiosk" ? <Navigate to="/kiosk" replace /> : <MembersPage />
            }
          />
          <Route
            path="/zones"
            element={
              user.role === "kiosk" ? <Navigate to="/kiosk" replace /> : <ZonesDevicesPage />
            }
          />
          <Route
            path="/reports"
            element={
              user.role === "kiosk" ? <Navigate to="/kiosk" replace /> : <ReportsPage />
            }
          />
          <Route path="/kiosk" element={<KioskIndexPage />} />
          <Route
            path="/settings"
            element={
              user.role === "admin" ? <SettingsPage /> : <Navigate to="/" replace />
            }
          />
          <Route path="*" element={<Navigate to="/" replace />} />
        </Route>
      )}
    </Routes>
  );
}

export default function App() {
  return (
    <BrowserRouter>
      <AppProvider>
        <AppRoutes />
      </AppProvider>
    </BrowserRouter>
  );
}
