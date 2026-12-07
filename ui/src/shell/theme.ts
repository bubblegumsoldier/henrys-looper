//! Light (paper) or Night (stage). One class on `<html>` switches every token in
//! `design/tokens.css`; the choice is remembered. Without a stored choice the system's
//! appearance decides, so a Mac in dark mode opens the app in Night.

import { useSyncExternalStore } from "react";

export type Theme = "light" | "night";

const KEY = "looper.theme";

function systemTheme(): Theme {
  try {
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "night" : "light";
  } catch {
    return "light";
  }
}

function stored(): Theme | null {
  try {
    const v = localStorage.getItem(KEY);
    return v === "night" || v === "light" ? v : null;
  } catch {
    return null;
  }
}

let current: Theme = typeof window === "undefined" ? "light" : (stored() ?? systemTheme());
const listeners = new Set<() => void>();

function apply(): void {
  if (typeof document === "undefined") return;
  document.documentElement.classList.toggle("night", current === "night");
}
apply();

export function theme(): Theme {
  return current;
}

export function setTheme(next: Theme): void {
  current = next;
  try {
    localStorage.setItem(KEY, next);
  } catch {
    /* a convenience only */
  }
  apply();
  for (const l of listeners) l();
}

export function toggleTheme(): void {
  setTheme(current === "night" ? "light" : "night");
}

export function useTheme(): Theme {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => current,
  );
}
