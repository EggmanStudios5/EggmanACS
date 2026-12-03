import React, { useState } from "react";
import { Eye, EyeOff, Lock, ShieldCheck } from "lucide-react";
import { useApp } from "../context/AppContext";
import { api, formatErrorMessage } from "../lib/api";

export function LoginPage() {
  const { setupRequired, publicSettings, refreshAuthAndSettings } = useApp();
  const [username, setUsername] = useState("");
  const [displayName, setDisplayName] = useState("");
  const [password, setPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleSubmit = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setError(null);
    setSubmitting(true);
    try {
      if (setupRequired) {
        await api.initialSetup({
          username: username.trim(),
          display_name: displayName.trim(),
          password,
        });
      } else {
        await api.login({ username: username.trim(), password });
      }
      await refreshAuthAndSettings();
    } catch (err) {
      setError(formatErrorMessage(err));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="flex min-h-screen items-center justify-center bg-slate-100 px-4 py-10 dark:bg-slate-950">
      <div className="w-full max-w-md rounded-2xl border border-slate-200 bg-white p-6 shadow-xl sm:p-8 dark:border-slate-800 dark:bg-slate-900">
        <div className="mb-6 flex flex-col items-center text-center">
          {publicSettings.logo_url ? (
            <img
              src={publicSettings.logo_url}
              alt={publicSettings.org_name}
              className="mb-3 h-14 w-14 rounded-xl object-contain"
            />
          ) : (
            <div
              className="mb-3 flex h-12 w-12 items-center justify-center rounded-xl text-white shadow-md"
              style={{ backgroundColor: "var(--accent)" }}
            >
              <ShieldCheck className="h-6 w-6" />
            </div>
          )}
          <h1 className="text-xl font-bold tracking-tight">{publicSettings.org_name}</h1>
          <p className="mt-1 text-sm text-slate-500 dark:text-slate-400">
            {setupRequired
              ? "Initial Setup — Create your primary administrator account"
              : "Sign in to manage access, attendance & occupancy"}
          </p>
        </div>

        {error && (
          <div
            role="alert"
            className="mb-4 rounded-xl border border-rose-200 bg-rose-50 px-3.5 py-2.5 text-sm text-rose-700 dark:border-rose-900/60 dark:bg-rose-950/60 dark:text-rose-300"
          >
            {error}
          </div>
        )}

        <form onSubmit={handleSubmit} className="space-y-4">
          <div>
            <label htmlFor="auth-username" className="mb-1.5 block text-sm font-medium">
              Username
            </label>
            <input
              id="auth-username"
              name="username"
              type="text"
              autoComplete="username"
              spellCheck={false}
              autoCapitalize="none"
              autoCorrect="off"
              enterKeyHint="next"
              required
              minLength={3}
              maxLength={64}
              value={username}
              onChange={(e) => setUsername(e.target.value)}
              placeholder="admin"
              className="w-full rounded-xl border border-slate-300 bg-white px-3.5 py-2.5 text-sm outline-none transition focus:border-blue-500 focus:ring-2 focus:ring-blue-500/20 dark:border-slate-700 dark:bg-slate-950"
            />
          </div>

          {setupRequired && (
            <div>
              <label htmlFor="auth-display-name" className="mb-1.5 block text-sm font-medium">
                Display Name
              </label>
              <input
                id="auth-display-name"
                name="displayName"
                type="text"
                autoComplete="name"
                enterKeyHint="next"
                required
                maxLength={100}
                value={displayName}
                onChange={(e) => setDisplayName(e.target.value)}
                placeholder="System Administrator"
                className="w-full rounded-xl border border-slate-300 bg-white px-3.5 py-2.5 text-sm outline-none transition focus:border-blue-500 focus:ring-2 focus:ring-blue-500/20 dark:border-slate-700 dark:bg-slate-950"
              />
            </div>
          )}

          <div>
            <label htmlFor="auth-password" className="mb-1.5 block text-sm font-medium">
              Password
            </label>
            <div className="relative">
              <input
                id="auth-password"
                name="password"
                type={showPassword ? "text" : "password"}
                autoComplete={setupRequired ? "new-password" : "current-password"}
                enterKeyHint="done"
                required
                minLength={setupRequired ? 10 : 1}
                maxLength={128}
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                placeholder={setupRequired ? "Minimum 10 characters" : "Enter your password"}
                className="w-full rounded-xl border border-slate-300 bg-white py-2.5 pl-3.5 pr-10 text-sm outline-none transition focus:border-blue-500 focus:ring-2 focus:ring-blue-500/20 dark:border-slate-700 dark:bg-slate-950"
              />
              <button
                type="button"
                onClick={() => setShowPassword((v) => !v)}
                aria-label={showPassword ? "Hide password" : "Show password"}
                className="absolute right-2.5 top-1/2 -translate-y-1/2 rounded-md p-1 text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200"
              >
                {showPassword ? <EyeOff className="h-4 w-4" /> : <Eye className="h-4 w-4" />}
              </button>
            </div>
          </div>

          <button
            type="submit"
            disabled={submitting}
            className="flex w-full items-center justify-center gap-2 rounded-xl px-4 py-2.5 text-sm font-semibold text-white shadow-sm transition hover:opacity-95 disabled:opacity-60"
            style={{ backgroundColor: "var(--accent)" }}
          >
            <Lock className="h-4 w-4" />
            <span>
              {submitting
                ? "Please wait..."
                : setupRequired
                  ? "Create Admin & Sign In"
                  : "Sign In"}
            </span>
          </button>
        </form>
      </div>
    </div>
  );
}
