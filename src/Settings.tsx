import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { type AppConfig, type ThemeMode, resolveTheme } from "./types";

const DEFAULT_MODELS = [
  "gemini-3.8-flash",
  "gemini-3.5-flash-lite",
  "gemini-3.1-flash-lite",
  "gemini-2.5-flash",
  "gemini-4-hydrogen",
];

const THEMES: { id: ThemeMode; label: string }[] = [
  { id: "auto", label: "Auto" },
  { id: "light", label: "Light" },
  { id: "dark", label: "Dark" },
];

export function Settings() {
  const [saved, setSaved] = useState<AppConfig | null>(null);
  const [draft, setDraft] = useState<AppConfig | null>(null);
  const [prevSaved, setPrevSaved] = useState<AppConfig | null>(null);
  const [showKey, setShowKey] = useState(false);
  const [models, setModels] = useState<string[]>(DEFAULT_MODELS);
  const [learnedCount, setLearnedCount] = useState<number>(0);
  const [testStatus, setTestStatus] = useState<{
    kind: "idle" | "busy" | "ok" | "err";
    msg: string;
  }>({ kind: "idle", msg: "" });
  const [toast, setToast] = useState("");

  useEffect(() => {
    document.body.className = "settings-mode";
    invoke<AppConfig>("get_config").then((cfg) => {
      setSaved(cfg);
      setDraft(cfg);
      document.documentElement.dataset.theme = resolveTheme(cfg.theme);
    });
    invoke<number>("get_learned_count").then(setLearnedCount).catch(() => {});

    const unlisten = listen<AppConfig>("config-changed", (e) => {
      setSaved(e.payload);
      setDraft((cur) => (cur ? { ...cur, liveSuggest: e.payload.liveSuggest, autoFix: e.payload.autoFix } : e.payload));
    });

    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onMq = () => {
      setDraft((cur) => {
        if (cur?.theme === "auto") {
          document.documentElement.dataset.theme = resolveTheme("auto");
        }
        return cur;
      });
    };
    mq.addEventListener("change", onMq);
    return () => {
      mq.removeEventListener("change", onMq);
      unlisten.then((f) => f());
    };
  }, []);

  useEffect(() => {
    if (!draft) return;
    document.documentElement.dataset.theme = resolveTheme(draft.theme);
  }, [draft?.theme]);

  if (!draft || !saved) return null;

  const dirty = JSON.stringify(draft) !== JSON.stringify(saved);

  const patch = (next: Partial<AppConfig>) => {
    setDraft((cur) => (cur ? { ...cur, ...next } : cur));
  };

  const handleSave = async () => {
    const previous = saved;
    try {
      const out = await invoke<AppConfig>("save_app_config", { config: draft });
      setPrevSaved(previous);
      setSaved(out);
      setDraft(out);
      setToast("Saved");
      window.setTimeout(() => setToast(""), 4500);
    } catch (err) {
      setTestStatus({ kind: "err", msg: String(err) });
    }
  };

  const handleUndo = async () => {
    if (!prevSaved) return;
    const out = await invoke<AppConfig>("save_app_config", {
      config: prevSaved,
    });
    setSaved(out);
    setDraft(out);
    setPrevSaved(null);
    setToast("");
  };

  const handleReset = async () => {
    const previous = saved;
    const out = await invoke<AppConfig>("reset_app_config");
    setPrevSaved(previous);
    setSaved(out);
    setDraft(out);
    setTestStatus({ kind: "idle", msg: "" });
    setToast("Defaults restored");
    window.setTimeout(() => setToast(""), 4500);
  };

  const handleCancel = () => {
    if (dirty) {
      setDraft(saved);
      setTestStatus({ kind: "idle", msg: "" });
    } else {
      getCurrentWindow().close();
    }
  };

  const handleTest = async () => {
    setTestStatus({ kind: "busy", msg: "Testing…" });
    let modelToTest = draft.geminiModel.trim();
    // Fetch live models for this key so the dropdown always reflects real API IDs.
    try {
      const live = await invoke<string[]>("list_gemini_models", {
        apiKey: draft.geminiApiKey,
      });
      if (live.length > 0) {
        setModels(live);
        if (!live.includes(modelToTest)) {
          modelToTest = live[0];
          patch({ geminiModel: modelToTest });
        }
      }
    } catch {
      // Fall through to direct generateContent test so its error surfaces.
    }
    try {
      const out = await invoke<string>("test_gemini_key", {
        apiKey: draft.geminiApiKey,
        model: modelToTest,
      });
      setTestStatus({ kind: "ok", msg: `OK (${modelToTest}) — "${out}"` });
    } catch (err) {
      setTestStatus({ kind: "err", msg: String(err) });
    }
  };

  return (
    <div className="settings-shell">
      <header className="settings-header">
        <div className="brand">
          <div className="brand-mark">N</div>
          <span className="brand-name">Neat</span>
        </div>
        <div className="segmented" role="group" aria-label="Theme">
          {THEMES.map((t) => (
            <button
              key={t.id}
              type="button"
              aria-pressed={draft.theme === t.id}
              className={draft.theme === t.id ? "active" : ""}
              onClick={() => patch({ theme: t.id })}
            >
              {t.label}
            </button>
          ))}
        </div>
      </header>

      <section className="card">
        <div className="row">
          <span className="row-label">Live Suggestion</span>
          <button
            type="button"
            role="switch"
            aria-checked={draft.liveSuggest}
            className={`toggle${draft.liveSuggest ? " on" : ""}`}
            aria-label="Live Suggestion"
            onClick={() => patch({ liveSuggest: !draft.liveSuggest })}
          />
        </div>
        <div className="row">
          <span className="row-label">Auto-Fix (EN + ID)</span>
          <button
            type="button"
            role="switch"
            aria-checked={draft.autoFix}
            className={`toggle${draft.autoFix ? " on" : ""}`}
            aria-label="Auto-Fix"
            onClick={() => patch({ autoFix: !draft.autoFix })}
          />
        </div>
        <div className="row">
          <span className="row-label">AI Learn</span>
          <button
            type="button"
            role="switch"
            aria-checked={draft.aiLearn}
            className={`toggle${draft.aiLearn ? " on" : ""}`}
            aria-label="AI Learn"
            onClick={() => patch({ aiLearn: !draft.aiLearn })}
          />
        </div>
        <div className="row">
          <span className="row-label">Dictionary</span>
          <div className="row-actions">
            <button
              type="button"
              className="btn sm"
              onClick={async () => {
                try {
                  await invoke("open_custom_dict");
                } catch (err) {
                  setTestStatus({ kind: "err", msg: String(err) });
                }
              }}
            >
              Edit
            </button>
            <button
              type="button"
              className="btn sm"
              onClick={async () => {
                try {
                  const n = await invoke<number>("reload_custom_dict");
                  setToast(`Loaded ${n} custom entries`);
                  window.setTimeout(() => setToast(""), 3000);
                } catch (err) {
                  setTestStatus({ kind: "err", msg: String(err) });
                }
              }}
            >
              Reload
            </button>
            <button
              type="button"
              className="btn sm"
              disabled={learnedCount === 0}
              onClick={async () => {
                try {
                  await invoke("clear_learned_dict");
                  setLearnedCount(0);
                  setToast("Learned memory cleared");
                  window.setTimeout(() => setToast(""), 3000);
                } catch (err) {
                  setTestStatus({ kind: "err", msg: String(err) });
                }
              }}
            >
              Clear ({learnedCount})
            </button>
          </div>
        </div>
        <div className="row">
          <span className="row-label">Start with Windows</span>
          <button
            type="button"
            role="switch"
            aria-checked={draft.autostart}
            className={`toggle${draft.autostart ? " on" : ""}`}
            aria-label="Start with Windows"
            onClick={() => patch({ autostart: !draft.autostart })}
          />
        </div>
      </section>

      <section className="field-group">
        <div className="field">
          <label htmlFor="apiKey">Gemini API Key</label>
          <div className="input-row">
            <input
              id="apiKey"
              className="input"
              type={showKey ? "text" : "password"}
              value={draft.geminiApiKey}
              placeholder="AIza..."
              onChange={(e) => patch({ geminiApiKey: e.target.value })}
            />
            <button
              type="button"
              className="btn"
              onClick={() => setShowKey((s) => !s)}
            >
              {showKey ? "Hide" : "Show"}
            </button>
          </div>
        </div>

        <div className="field">
          <label htmlFor="model">Model</label>
          <div className="input-row">
            <input
              id="model"
              list="gemini-models"
              className="input"
              value={draft.geminiModel}
              onChange={(e) => patch({ geminiModel: e.target.value })}
            />
            <datalist id="gemini-models">
              {models.map((m) => (
                <option key={m} value={m} />
              ))}
            </datalist>
            <button
              type="button"
              className="btn"
              disabled={!draft.geminiApiKey.trim() || testStatus.kind === "busy"}
              onClick={handleTest}
            >
              Test
            </button>
          </div>
        </div>

        {testStatus.kind !== "idle" && (
          <div
            className={`status-line${
              testStatus.kind === "ok"
                ? " ok"
                : testStatus.kind === "err"
                  ? " err"
                  : ""
            }`}
          >
            {testStatus.msg}
          </div>
        )}
      </section>

      <div className="shortcuts">
        <span>
          <span className="kbd">→</span>/<span className="kbd">Tab</span> Pick &nbsp;·&nbsp;{" "}
          <span className="kbd">Ctrl+A</span>/<span className="kbd">Alt+Q</span> AI
        </span>
        <span>EN + ID offline</span>
      </div>

      {toast && (
        <div className="toast">
          <span>{toast}</span>
          {prevSaved && (
            <button type="button" onClick={handleUndo}>
              Undo
            </button>
          )}
        </div>
      )}

      <footer className="footer">
        <button type="button" className="btn ghost" onClick={handleReset}>
          Reset Default
        </button>
        <div className="footer-right">
          <button type="button" className="btn" onClick={handleCancel}>
            {dirty ? "Cancel" : "Close"}
          </button>
          <button
            type="button"
            className="btn primary"
            disabled={!dirty}
            onClick={handleSave}
          >
            Save
          </button>
        </div>
      </footer>
    </div>
  );
}
