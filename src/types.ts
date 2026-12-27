export type ThemeMode = "auto" | "light" | "dark";
export type AiMode = "fix" | "natural" | "shorten" | "custom";

export interface AppConfig {
  theme: ThemeMode;
  liveSuggest: boolean;
  autoFix: boolean;
  aiLearn: boolean;
  geminiApiKey: string;
  geminiModel: string;
  autostart: boolean;
}

export interface SuggestPayload {
  visible: boolean;
  original: string;
  candidates: string[];
  confident: boolean;
  x: number;
  y: number;
}

export interface SelectPayload {
  visible: boolean;
  text: string;
  hwnd: number;
  x: number;
  y: number;
}

export interface AiResult {
  text: string;
  note?: string | null;
}

export function resolveTheme(theme: ThemeMode): "light" | "dark" {
  if (theme === "light" || theme === "dark") return theme;
  return window.matchMedia("(prefers-color-scheme: dark)").matches
    ? "dark"
    : "light";
}
