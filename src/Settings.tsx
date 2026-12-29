import { useEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  type AppConfig,
  type CustomEntry,
  type LanguagePackInfo,
  type LearnedFix,
  type ThemeMode,
  type UpdateInfo,
  resolveTheme,
} from "./types";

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

const HOTKEYS: { id: string; label: string }[] = [
  { id: "alt+q", label: "Alt+Q" },
  { id: "alt+a", label: "Alt+A" },
  { id: "ctrl+shift+a", label: "Ctrl+Shift+A" },
  { id: "ctrl+space", label: "Ctrl+Space" },
  { id: "none", label: "Off" },
];

export function Settings() {
  const [saved, setSaved] = useState<AppConfig | null>(null);
  const [draft, setDraft] = useState<AppConfig | null>(null);
  const [prevSaved, setPrevSaved] = useState<AppConfig | null>(null);
  const [view, setView] = useState<"main" | "manage" | "shortcuts">("main");
  const [customEntries, setCustomEntries] = useState<CustomEntry[]>([]);
  const [entryTrigger, setEntryTrigger] = useState("");
  const [entryResult, setEntryResult] = useState("");
  const [entryQuery, setEntryQuery] = useState("");
  const [entryError, setEntryError] = useState("");
  const [showKey, setShowKey] = useState(false);
  const [models, setModels] = useState<string[]>(DEFAULT_MODELS);
  const [learnedCount, setLearnedCount] = useState<number>(0);
  const [appVersion, setAppVersion] = useState<string>("");
  const [fixes, setFixes] = useState<LearnedFix[]>([]);
  const [fixQuery, setFixQuery] = useState("");
  const [langs, setLangs] = useState<LanguagePackInfo[]>([]);
  const [busyLang, setBusyLang] = useState<string | null>(null);
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [testStatus, setTestStatus] = useState<{
    kind: "idle" | "busy" | "ok" | "err";
    msg: string;
  }>({ kind: "idle", msg: "" });
  const [toast, setToast] = useState("");
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const showToast = (msg: string, ms = 3500) => {
    setToast(msg);
    window.setTimeout(() => setToast((cur) => (cur === msg ? "" : cur)), ms);
  };

  const refreshManageData = () => {
    invoke<number>("get_learned_count").then(setLearnedCount).catch(() => {});
    invoke<LearnedFix[]>("get_learned_fixes").then(setFixes).catch(() => {});
    invoke<LanguagePackInfo[]>("get_language_packs").then(setLangs).catch(() => {});
    invoke<CustomEntry[]>("get_custom_entries").then(setCustomEntries).catch(() => {});
  };

  const handleSaveEntry = async (e?: React.FormEvent) => {
    e?.preventDefault();
    setEntryError("");
    try {
      const next = await invoke<CustomEntry[]>("save_custom_entry", {
        trigger: entryTrigger,
        result: entryResult,
      });
      setCustomEntries(next);
      setEntryTrigger("");
      setEntryResult("");
      showToast("Saved", 2500);
    } catch (err) {
      setEntryError(String(err));
    }
  };

  const handleRemoveEntry = async (trigger: string) => {
    try {
      const next = await invoke<CustomEntry[]>("remove_custom_entry", { trigger });
      setCustomEntries(next);
    } catch (err) {
      showToast(String(err), 3500);
    }
  };

  useEffect(() => {
    document.body.className = "settings-mode";
    getVersion().then(setAppVersion).catch(() => {});
    invoke<AppConfig>("get_config").then((cfg) => {
      setSaved(cfg);
      setDraft(cfg);
      document.documentElement.dataset.theme = resolveTheme(cfg.theme);
    });
    refreshManageData();

    const unlisten = listen<AppConfig>("config-changed", (e) => {
      setSaved(e.payload);
      setDraft((cur) =>
        cur
          ? {
              ...cur,
              liveSuggest: e.payload.liveSuggest,
              autoFix: e.payload.autoFix,
              blockedApps: e.payload.blockedApps,
              enabledLangs: e.payload.enabledLangs,
            }
          : e.payload,
      );
    });

    const unlistenUpdate = listen<UpdateInfo>("update-available", (e) => {
      setUpdateInfo(e.payload);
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
      unlistenUpdate.then((f) => f());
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
      showToast("Saved", 4500);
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
    refreshManageData();
    showToast("Defaults restored", 4500);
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

  const handleExport = async () => {
    try {
      const json = await invoke<string>("export_dictionary_backup");
      const blob = new Blob([json], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `neat-backup-${new Date().toISOString().slice(0, 10)}.json`;
      a.click();
      URL.revokeObjectURL(url);
      showToast("Backup exported");
    } catch (err) {
      showToast(String(err), 4500);
    }
  };

  const handleImportFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    try {
      const text = await file.text();
      const [customAdded, learnedAdded] = await invoke<[number, number]>(
        "import_dictionary_backup",
        { json: text },
      );
      refreshManageData();
      showToast(`Imported +${customAdded} custom, +${learnedAdded} learned`, 4500);
    } catch (err) {
      showToast(String(err), 4500);
    }
  };

  const handleRemoveFix = async (bad: string) => {
    try {
      await invoke("remove_learned_fix", { bad });
      setFixes((cur) => cur.filter((f) => f.bad !== bad));
      setLearnedCount((n) => Math.max(0, n - 1));
    } catch (err) {
      showToast(String(err), 4000);
    }
  };

  const handleToggleLang = async (code: string, enabled: boolean) => {
    setBusyLang(code);
    try {
      const out = await invoke<AppConfig>("toggle_language_pack", { code, enabled });
      setSaved(out);
      setDraft(out);
      refreshManageData();
      showToast(enabled ? `${code.toUpperCase()} enabled` : `${code.toUpperCase()} disabled`);
    } catch (err) {
      showToast(String(err), 4500);
    } finally {
      setBusyLang(null);
    }
  };

  const handleCheckUpdate = async () => {
    setCheckingUpdate(true);
    try {
      const info = await invoke<UpdateInfo>("check_for_update");
      setUpdateInfo(info);
    } catch (err) {
      showToast(String(err), 4000);
    } finally {
      setCheckingUpdate(false);
    }
  };

  const handleInstallUpdate = async () => {
    setInstallingUpdate(true);
    showToast("Downloading update…", 10000);
    try {
      await invoke("install_update");
    } catch (err) {
      showToast(String(err), 5000);
      setInstallingUpdate(false);
    }
  };

  const filteredFixes = fixes.filter((f) => {
    const q = fixQuery.trim().toLowerCase();
    if (!q) return true;
    return f.bad.toLowerCase().includes(q) || f.good.toLowerCase().includes(q);
  });

  const filteredEntries = customEntries.filter((item) => {
    const q = entryQuery.trim().toLowerCase();
    if (!q) return true;
    return item.key.toLowerCase().includes(q) || item.value.toLowerCase().includes(q);
  });

  const hotkeyLabel = HOTKEYS.find((h) => h.id === draft.aiHotkey)?.label ?? "Alt+Q";

  if (view === "shortcuts") {
    return (
      <div className="settings-shell">
        <header className="settings-header">
          <button
            type="button"
            className="btn sm"
            onClick={() => setView("main")}
          >
            ← Back
          </button>
          <span className="manage-title">Shortcuts</span>
          <button
            type="button"
            className="btn sm"
            onClick={() => invoke("open_custom_dict").catch((err) => showToast(String(err), 4000))}
          >
            File
          </button>
        </header>

        <form className="field-group" onSubmit={handleSaveEntry}>
          <div className="field">
            <label htmlFor="entryTrigger">Type</label>
            <input
              id="entryTrigger"
              className="input"
              placeholder=";salam or word"
              value={entryTrigger}
              onChange={(e) => {
                setEntryTrigger(e.target.value);
                if (entryError) setEntryError("");
              }}
            />
          </div>
          <div className="field">
            <label htmlFor="entryResult">Result</label>
            <div className="input-row">
              <input
                id="entryResult"
                className="input"
                placeholder="Optional (leave empty for word)"
                value={entryResult}
                onChange={(e) => {
                  setEntryResult(e.target.value);
                  if (entryError) setEntryError("");
                }}
              />
              <button
                type="submit"
                className="btn primary"
                disabled={!entryTrigger.trim()}
              >
                Add
              </button>
            </div>
          </div>
          {entryError && <div className="status-line err">{entryError}</div>}
        </form>

        <section className="field-group shortcut-list-panel">
          <div className="section-head">
            <span className="field-title">Saved ({customEntries.length})</span>
            <button
              type="button"
              className="btn sm"
              onClick={async () => {
                try {
                  const n = await invoke<number>("reload_custom_dict");
                  refreshManageData();
                  showToast(`Loaded ${n} entries`, 2500);
                } catch (err) {
                  showToast(String(err), 3500);
                }
              }}
            >
              Reload
            </button>
          </div>
          <input
            className="input"
            placeholder="Search…"
            value={entryQuery}
            onChange={(e) => setEntryQuery(e.target.value)}
          />
          <div className="fix-list shortcut-list">
            {filteredEntries.length === 0 ? (
              <div className="empty-line">No saved entries</div>
            ) : (
              filteredEntries.map((item) => (
                <div key={item.key.toLowerCase()} className="fix-item">
                  <button
                    type="button"
                    className="entry-pick"
                    onClick={() => {
                      setEntryTrigger(item.key);
                      setEntryResult(item.value);
                      setEntryError("");
                    }}
                  >
                    {item.value ? (
                      <>
                        <span className="fix-bad">{item.key}</span> → {item.value}
                      </>
                    ) : (
                      item.key
                    )}
                  </button>
                  <button
                    type="button"
                    className="fix-del"
                    aria-label={`Remove ${item.key}`}
                    onClick={() => handleRemoveEntry(item.key)}
                  >
                    ×
                  </button>
                </div>
              ))
            )}
          </div>
        </section>

        {toast && (
          <div className="toast">
            <span>{toast}</span>
          </div>
        )}

        <footer className="footer">
          <span className="shortcut-hint">Space after trigger</span>
          <button type="button" className="btn primary" onClick={() => setView("main")}>
            Done
          </button>
        </footer>
      </div>
    );
  }

  if (view === "manage") {
    return (
      <div className="settings-shell">
        <header className="settings-header">
          <button
            type="button"
            className="btn sm"
            onClick={() => setView("main")}
          >
            ← Back
          </button>
          <span className="manage-title">Manage</span>
          <button
            type="button"
            className="btn sm"
            disabled={checkingUpdate}
            onClick={handleCheckUpdate}
          >
            {checkingUpdate ? "…" : "Update"}
          </button>
        </header>

        <div className="manage-scroll">
          {updateInfo && (
            <div className="status-banner">
              <span>
                {updateInfo.hasUpdate
                  ? `v${updateInfo.latest} available`
                  : `Up to date (v${updateInfo.current})`}
              </span>
              {updateInfo.hasUpdate && (
                <div className="row-actions">
                  <button
                    type="button"
                    className="btn sm"
                    onClick={() => invoke("open_url", { url: updateInfo.url })}
                  >
                    Notes
                  </button>
                  <button
                    type="button"
                    className="btn sm primary"
                    disabled={installingUpdate}
                    onClick={handleInstallUpdate}
                  >
                    {installingUpdate ? "Installing…" : "Install"}
                  </button>
                </div>
              )}
            </div>
          )}

          <section className="card">
            <div className="row">
              <span className="row-label">Ctrl+A Popup</span>
              <button
                type="button"
                role="switch"
                aria-checked={draft.ctrlAPopup}
                className={`toggle${draft.ctrlAPopup ? " on" : ""}`}
                aria-label="Ctrl+A Popup"
                onClick={() => patch({ ctrlAPopup: !draft.ctrlAPopup })}
              />
            </div>
            <div className="row">
              <span className="row-label">AI Hotkey</span>
              <select
                className="select"
                value={draft.aiHotkey}
                onChange={(e) => patch({ aiHotkey: e.target.value })}
              >
                {HOTKEYS.map((h) => (
                  <option key={h.id} value={h.id}>
                    {h.label}
                  </option>
                ))}
              </select>
            </div>
            <div className="row">
              <span className="row-label">Backup</span>
              <div className="row-actions">
                <button type="button" className="btn sm" onClick={handleExport}>
                  Export
                </button>
                <button
                  type="button"
                  className="btn sm"
                  onClick={() => fileInputRef.current?.click()}
                >
                  Import
                </button>
                <input
                  ref={fileInputRef}
                  type="file"
                  accept=".json,application/json"
                  hidden
                  onChange={handleImportFile}
                />
              </div>
            </div>
          </section>

          <section className="field-group">
            <div className="section-head">
              <span className="field-title">Languages</span>
            </div>
            <div className="lang-grid">
              {langs.map((l) => (
                <button
                  key={l.code}
                  type="button"
                  disabled={l.builtIn || busyLang === l.code}
                  className={`lang-chip${l.enabled ? " on" : ""}`}
                  onClick={() => handleToggleLang(l.code, !l.enabled)}
                >
                  <span>{l.label}</span>
                  <span className="lang-meta">
                    {busyLang === l.code ? "…" : l.builtIn ? "✓" : l.enabled ? "ON" : "OFF"}
                  </span>
                </button>
              ))}
            </div>
          </section>

          {draft.blockedApps.length > 0 && (
            <section className="field-group">
              <span className="field-title">Paused Apps</span>
              <div className="chip-wrap">
                {draft.blockedApps.map((exe) => (
                  <button
                    key={exe}
                    type="button"
                    className="btn sm"
                    onClick={() =>
                      patch({ blockedApps: draft.blockedApps.filter((b) => b !== exe) })
                    }
                  >
                    {exe} ×
                  </button>
                ))}
              </div>
            </section>
          )}

          <section className="field-group">
            <div className="section-head">
              <span className="field-title">AI Fixes ({fixes.length})</span>
              <button
                type="button"
                className="btn sm"
                disabled={learnedCount === 0}
                onClick={async () => {
                  try {
                    await invoke("clear_learned_dict");
                    setLearnedCount(0);
                    setFixes([]);
                    showToast("Learned memory cleared");
                  } catch (err) {
                    showToast(String(err), 4000);
                  }
                }}
              >
                Clear All ({learnedCount})
              </button>
            </div>
            <input
              className="input"
              placeholder="Filter fixes…"
              value={fixQuery}
              onChange={(e) => setFixQuery(e.target.value)}
            />
            <div className="fix-list">
              {filteredFixes.length === 0 ? (
                <div className="empty-line">No matching fixes</div>
              ) : (
                filteredFixes.map((f) => (
                  <div key={f.bad} className="fix-item">
                    <span className="fix-text">
                      <span className="fix-bad">{f.bad}</span> → {f.good}
                    </span>
                    <button
                      type="button"
                      className="fix-del"
                      aria-label={`Remove ${f.bad}`}
                      onClick={() => handleRemoveFix(f.bad)}
                    >
                      ×
                    </button>
                  </div>
                ))
              )}
            </div>
          </section>
        </div>

        {toast && (
          <div className="toast">
            <span>{toast}</span>
          </div>
        )}

        <footer className="footer">
          <button type="button" className="btn ghost" onClick={() => setView("main")}>
            Done
          </button>
          <div className="footer-right">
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

  return (
    <div className="settings-shell">
      <header className="settings-header">
        <div className="brand">
          <div className="brand-mark">N</div>
          <span className="brand-name">Neat</span>
          {appVersion && <span className="brand-ver">v{appVersion}</span>}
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
              onClick={() => {
                refreshManageData();
                setView("shortcuts");
              }}
            >
              Shortcuts
            </button>
            <button
              type="button"
              className="btn sm"
              onClick={() => {
                refreshManageData();
                setView("manage");
              }}
            >
              Manage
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
          {draft.ctrlAPopup && (
            <>
              <span className="kbd">Ctrl+A</span>/
            </>
          )}
          <span className="kbd">{hotkeyLabel}</span> AI
        </span>
        <span>{draft.enabledLangs.map((l) => l.toUpperCase()).join(" + ")}</span>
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
