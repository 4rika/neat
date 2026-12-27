export type ThemeMode = "auto" | "light" | "dark";

export interface AppConfig {
  theme: ThemeMode;
  liveSuggest: boolean;
  autoFix: boolean;
  aiLearn: boolean;
  geminiApiKey: string;
  geminiModel: string;
  autostart: boolean;
}

export function resolveTheme(theme: ThemeMode): "light" | "dark" {
  if (theme === "light" || theme === "dark") return theme;
  return window.matchMedia("(prefers-color-scheme: dark)").matches
    ? "dark"
    : "light";
}
