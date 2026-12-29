export type ThemeMode = "auto" | "light" | "dark";

export interface AppConfig {
  theme: ThemeMode;
  liveSuggest: boolean;
  autoFix: boolean;
  aiLearn: boolean;
  geminiApiKey: string;
  geminiModel: string;
  autostart: boolean;
  blockedApps: string[];
  ctrlAPopup: boolean;
  aiHotkey: string;
  enabledLangs: string[];
}

export interface LearnedFix {
  bad: string;
  good: string;
}

export interface CustomEntry {
  key: string;
  value: string;
  kind: "word" | "snippet" | "fix";
}

export interface LanguagePackInfo {
  code: string;
  label: string;
  builtIn: boolean;
  downloaded: boolean;
  enabled: boolean;
}

export interface UpdateInfo {
  current: string;
  latest: string;
  hasUpdate: boolean;
  url: string;
}

export function resolveTheme(theme: ThemeMode): "light" | "dark" {
  if (theme === "light" || theme === "dark") return theme;
  return window.matchMedia("(prefers-color-scheme: dark)").matches
    ? "dark"
    : "light";
}
