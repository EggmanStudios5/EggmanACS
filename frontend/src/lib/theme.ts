export type ThemePreference = "system" | "light" | "dark";

const STORAGE_KEY = "color-scheme";

export function getStoredThemePreference(): ThemePreference {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw === "light" || raw === "dark") {
      return raw;
    }
  } catch {
    // ignore storage restrictions
  }
  return "system";
}

export function getSystemPrefersDark(): boolean {
  if (typeof window === "undefined" || !window.matchMedia) {
    return false;
  }
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

export function getEffectiveScheme(pref: ThemePreference): "light" | "dark" {
  if (pref === "system") {
    return getSystemPrefersDark() ? "dark" : "light";
  }
  return pref;
}

export function applyThemePreference(pref: ThemePreference): void {
  const meta = document.querySelector<HTMLMetaElement>('meta[name="color-scheme"]');
  if (pref === "system") {
    try {
      localStorage.removeItem(STORAGE_KEY);
    } catch {
      // ignore
    }
    if (meta) {
      meta.content = "light dark";
    }
  } else {
    try {
      localStorage.setItem(STORAGE_KEY, pref);
    } catch {
      // ignore
    }
    if (meta) {
      meta.content = pref;
    }
  }
}

/**
 * Two-state quick toggle per Modern Web Guidance:
 * switches to the opposite of currently rendered scheme, and removes stored override
 * if the target matches the OS preference.
 */
export function toggleThemeQuick(currentPref: ThemePreference): ThemePreference {
  const currentlyDark = getEffectiveScheme(currentPref) === "dark";
  const target: "light" | "dark" = currentlyDark ? "light" : "dark";
  const osIsDark = getSystemPrefersDark();
  const nextPref: ThemePreference =
    (target === "dark" && osIsDark) || (target === "light" && !osIsDark) ? "system" : target;
  applyThemePreference(nextPref);
  return nextPref;
}
