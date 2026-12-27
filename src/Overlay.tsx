import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  type AiMode,
  type AiResult,
  type AppConfig,
  type SelectPayload,
  type SuggestPayload,
  resolveTheme,
} from "./types";

const AI_ACTIONS: { id: AiMode; label: string }[] = [
  { id: "fix", label: "Fix" },
  { id: "natural", label: "Natural" },
  { id: "shorten", label: "Shorten" },
  { id: "custom", label: "Ask AI" },
];

export function Overlay() {
  const [suggest, setSuggest] = useState<SuggestPayload | null>(null);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [selectData, setSelectData] = useState<SelectPayload | null>(null);
  const [activeMode, setActiveMode] = useState<AiMode | null>(null);
  const [customPrompt, setCustomPrompt] = useState("");
  const [loading, setLoading] = useState(false);
  const [result, setResult] = useState<string>("");
  const [note, setNote] = useState<string>("");
  const [error, setError] = useState<string>("");
  const [applied, setApplied] = useState(false);
  const askInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    document.body.className = "overlay-mode";
    const applyTheme = (mode: AppConfig["theme"]) => {
      document.documentElement.dataset.theme = resolveTheme(mode);
    };

    invoke<AppConfig>("get_config")
      .then((cfg) => applyTheme(cfg.theme))
      .catch(() => applyTheme("auto"));

    const unlistenCfg = listen<AppConfig>("config-changed", (e) => {
      applyTheme(e.payload.theme);
    });
    const unlistenSug = listen<SuggestPayload>("overlay-suggest", (e) => {
      setSelectData(null);
      setActiveMode(null);
      setResult("");
      setNote("");
      setError("");
      setApplied(false);
      setSelectedIdx(0);
      setSuggest(e.payload);
    });
    const unlistenIdx = listen<number>("overlay-suggest-index", (e) => {
      setSelectedIdx(e.payload);
    });
    const unlistenSel = listen<SelectPayload>("overlay-select", (e) => {
      setSuggest(null);
      setActiveMode(null);
      setCustomPrompt("");
      setResult("");
      setNote("");
      setError("");
      setApplied(false);
      setLoading(false);
      setSelectData(e.payload);
    });
    const unlistenHide = listen("overlay-hide", () => {
      setSuggest(null);
      setSelectData(null);
      setActiveMode(null);
      setCustomPrompt("");
      setResult("");
      setNote("");
      setError("");
      setApplied(false);
      setLoading(false);
    });

    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onMq = () => {
      invoke<AppConfig>("get_config")
        .then((cfg) => {
          if (cfg.theme === "auto") applyTheme("auto");
        })
        .catch(() => {});
    };
    mq.addEventListener("change", onMq);

    return () => {
      mq.removeEventListener("change", onMq);
      unlistenCfg.then((f) => f());
      unlistenSug.then((f) => f());
      unlistenIdx.then((f) => f());
      unlistenSel.then((f) => f());
      unlistenHide.then((f) => f());
    };
  }, []);

  const acceptSuggest = (word: string) => {
    if (!suggest) return;
    invoke("accept_suggestion", {
      original: suggest.original,
      replacement: word,
    }).catch(() => {});
    setSuggest(null);
  };

  const runAction = async (mode: AiMode, promptOverride?: string) => {
    if (!selectData || loading) return;
    if (mode === "custom" && promptOverride === undefined) {
      setActiveMode("custom");
      setError("");
      setApplied(false);
      await invoke("set_overlay_activatable", { activatable: true }).catch(
        () => {},
      );
      window.setTimeout(() => askInputRef.current?.focus(), 20);
      return;
    }
    if (mode !== "custom") {
      invoke("set_overlay_activatable", { activatable: false }).catch(() => {});
    }
    setActiveMode(mode);
    setLoading(true);
    setError("");
    setResult("");
    setNote("");
    setApplied(false);
    try {
      const out = await invoke<AiResult>("run_ai_action", {
        mode,
        text: selectData.text,
        customPrompt: mode === "custom" ? (promptOverride ?? customPrompt) : null,
      });
      setResult(out.text);
      setNote(out.note ?? "");
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  };

  const submitAsk = (e: React.FormEvent) => {
    e.preventDefault();
    if (!customPrompt.trim() || loading) return;
    runAction("custom", customPrompt.trim());
  };

  const applyText = () => {
    if (!selectData || !result) return;
    invoke("apply_replacement", { hwnd: selectData.hwnd, text: result }).catch(
      () => {},
    );
    setApplied(true);
    window.setTimeout(() => {
      invoke("dismiss_overlay").catch(() => {});
    }, 3500);
  };

  const undoApply = () => {
    if (!selectData) return;
    invoke("undo_replacement", { hwnd: selectData.hwnd }).catch(() => {});
    invoke("dismiss_overlay").catch(() => {});
  };

  const dismiss = () => {
    invoke("dismiss_overlay").catch(() => {});
  };

  if (suggest && suggest.candidates.length > 0) {
    return (
      <div className="overlay-root">
        <div className="suggest-bar" role="listbox" aria-label="Suggestions">
          {suggest.candidates.slice(0, 3).map((word, idx) => (
            <button
              key={word}
              type="button"
              className={`suggest-chip${idx === selectedIdx ? " primary" : ""}`}
              onClick={() => acceptSuggest(word)}
              title={idx === selectedIdx ? "Click or Tab" : `Click, →, or Alt+${idx + 1}`}
            >
              <span>{word}</span>
              {idx === selectedIdx && <span className="kbd">Tab</span>}
            </button>
          ))}
        </div>
      </div>
    );
  }

  if (selectData) {
    return (
      <div className="overlay-root">
        <div className="select-card">
          <div className="select-bar">
            {AI_ACTIONS.map((a) => (
              <button
                key={a.id}
                type="button"
                className={`action-btn${activeMode === a.id ? " active" : ""}`}
                disabled={loading}
                onClick={() => runAction(a.id)}
              >
                {a.label}
              </button>
            ))}
            <button
              type="button"
              className="icon-close"
              onClick={dismiss}
              aria-label="Close"
            >
              ×
            </button>
          </div>

          {activeMode === "custom" && (
            <form className="ask-form" onSubmit={submitAsk}>
              <input
                ref={askInputRef}
                className="input ask-input"
                type="text"
                value={customPrompt}
                placeholder="Ask AI (e.g. translate to Japanese)…"
                onChange={(e) => setCustomPrompt(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Escape") dismiss();
                }}
              />
              <button
                type="submit"
                className="btn primary ask-go"
                disabled={loading || !customPrompt.trim()}
              >
                Go
              </button>
            </form>
          )}

          {loading && <div className="preview-box muted">Thinking…</div>}
          {!loading && error && (
            <div className="preview-box err">
              {error}
              {error.includes("API key") && (
                <>
                  {" "}
                  <button
                    type="button"
                    className="btn ghost"
                    style={{ padding: "2px 6px", fontSize: "11px" }}
                    onClick={() => invoke("open_settings")}
                  >
                    Settings
                  </button>
                </>
              )}
            </div>
          )}
          {!loading && !error && result && (
            <>
              <div className="preview-box">{result}</div>
              {note && <div className="fix-note">{note}</div>}
              <div className="preview-footer">
                {applied ? (
                  <button type="button" className="btn" onClick={undoApply}>
                    Undo
                  </button>
                ) : (
                  <button
                    type="button"
                    className="btn primary"
                    onClick={applyText}
                  >
                    Apply
                  </button>
                )}
              </div>
            </>
          )}
        </div>
      </div>
    );
  }

  return null;
}
