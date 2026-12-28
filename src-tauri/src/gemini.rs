use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiResult {
    pub text: String,
    pub note: Option<String>,
}

#[derive(Deserialize)]
struct FixJsonResponse {
    text: String,
    #[serde(default)]
    note: Option<String>,
}

#[derive(Deserialize)]
struct GeminiResponse {
    candidates: Option<Vec<Candidate>>,
    error: Option<GeminiError>,
}

#[derive(Deserialize)]
struct Candidate {
    content: Option<Content>,
}

#[derive(Deserialize)]
struct Content {
    parts: Option<Vec<Part>>,
}

#[derive(Deserialize)]
struct Part {
    text: Option<String>,
    thought: Option<bool>,
}

#[derive(Deserialize)]
struct ModelsListResponse {
    models: Option<Vec<ModelInfo>>,
    error: Option<GeminiError>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelInfo {
    name: String,
    supported_generation_methods: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct GeminiError {
    message: Option<String>,
}

fn system_prompt(mode: &str) -> Result<&'static str, String> {
    match mode {
        "fix" => Ok(
            "You are a thorough proofreading and grammar editor for non-native writers. Fix ALL spelling, typos, grammar, verb tenses, subject-verb agreement, articles (a/an/the), prepositions, missing/wrong words, and punctuation in the SAME language while keeping the user's meaning and register. Return ONLY valid JSON: {\"text\":\"<corrected text>\",\"note\":\"<ultra-short 1-line summary of the top 1-3 grammar changes, e.g. 'a email → an email · was try → tried', or empty string if already correct>\"}. No markdown fences."
        ),
        "natural" => Ok(
            "You are a skilled native editor. Rewrite the user's text so it reads smoothly, clearly, and completely naturally like a fluent speaker wrote it, fixing any grammar or awkward phrasing while keeping the SAME language and meaning. Reply with ONLY the rewritten text — no explanations, no quotes, no markdown fences."
        ),
        "shorten" => Ok(
            "You are a concise editor. Rewrite the user's text to be noticeably shorter, tighter, and direct while fixing grammar and keeping the SAME language and core meaning. Cut filler words. Reply with ONLY the shortened text — no explanations, no quotes, no markdown fences."
        ),
        _ => Err(format!("Unknown action mode: {mode}")),
    }
}

const FALLBACK_MODELS: &[&str] = &[
    "gemini-3.5-flash-lite",
    "gemini-3.1-flash-lite",
    "gemini-2.5-flash",
    "gemini-3.8-flash",
];

async fn call_generate(
    client: &reqwest::Client,
    key: &str,
    model: &str,
    body: &serde_json::Value,
) -> Result<(reqwest::StatusCode, GeminiResponse), String> {
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={key}"
    );
    let resp = client
        .post(&url)
        .json(body)
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    let parsed: GeminiResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid API response ({status}): {e}"))?;
    Ok((status, parsed))
}

pub async fn transform_text(
    api_key: &str,
    model: &str,
    mode: &str,
    text: &str,
    custom_prompt: Option<&str>,
) -> Result<AiResult, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Missing Gemini API key — add it in Settings.".into());
    }
    let clean_text = text.trim();
    if clean_text.is_empty() && mode != "custom" {
        return Err("No text selected.".into());
    }
    let clean_model = model.trim().trim_start_matches("models/");
    let clean_model = if clean_model.is_empty() {
        crate::config::DEFAULT_GEMINI_MODEL
    } else {
        clean_model
    };

    let (instruction, user_payload) = if mode == "custom" {
        let prompt = custom_prompt.unwrap_or("").trim();
        if prompt.is_empty() {
            return Err("Type an instruction first.".into());
        }
        if clean_text.is_empty() {
            (
                "You are a helpful, concise writing assistant. Write the text requested by the user directly so it can be inserted at their cursor. Match the language of their request unless they ask for another language. Reply with ONLY the ready-to-paste text — no preamble, no explanations, no surrounding quotes, no markdown fences unless requested.",
                prompt.to_string(),
            )
        } else {
            (
                "You are a concise writing and translation assistant. Follow the user's instruction on the provided text. Reply with ONLY the resulting text — no explanations, no preamble, no surrounding quotes, no markdown fences unless requested.",
                format!("Instruction: {prompt}\n\nText:\n{clean_text}"),
            )
        }
    } else {
        (system_prompt(mode)?, clean_text.to_string())
    };

    let mut gen_cfg = serde_json::json!({
        "temperature": if mode == "fix" { 0.1 } else { 0.35 }
    });
    if mode == "fix" {
        gen_cfg["responseMimeType"] = serde_json::json!("application/json");
    }

    let body = serde_json::json!({
        "system_instruction": {
            "parts": [{ "text": instruction }]
        },
        "contents": [{
            "role": "user",
            "parts": [{ "text": user_payload }]
        }],
        "generationConfig": gen_cfg
    });

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let (mut status, mut parsed) = call_generate(&client, key, clean_model, &body).await?;
    // Auto-fallback to another Flash/Flash-Lite model once if quota/capacity hit (429 / 503).
    if matches!(status.as_u16(), 429 | 503) {
        if let Some(&alt) = FALLBACK_MODELS.iter().find(|&&m| m != clean_model) {
            if let Ok((s2, p2)) = call_generate(&client, key, alt, &body).await {
                status = s2;
                parsed = p2;
            }
        }
    }

    if !status.is_success() {
        let msg = parsed
            .error
            .and_then(|e| e.message)
            .unwrap_or_else(|| status.to_string());
        return Err(match status.as_u16() {
            401 | 403 => format!("Invalid Gemini API key: {msg}"),
            429 => "Gemini rate limit reached — try again shortly.".into(),
            _ => format!("Gemini error ({status}): {msg}"),
        });
    }

    let raw = parsed
        .candidates
        .and_then(|mut c| c.pop())
        .and_then(|c| c.content)
        .and_then(|c| c.parts)
        .and_then(|parts| {
            parts
                .into_iter()
                .rev()
                .find(|p| p.thought != Some(true) && p.text.as_ref().is_some_and(|t| !t.trim().is_empty()))
                .and_then(|p| p.text)
        })
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Gemini returned an empty response.".to_string())?;

    if mode == "fix" {
        let stripped = raw
            .trim_start_matches("```json")
            .trim_start_matches("```")
            .trim_end_matches("```")
            .trim();
        if let Ok(fix) = serde_json::from_str::<FixJsonResponse>(stripped) {
            let text = fix.text.trim().to_string();
            if !text.is_empty() {
                let note = fix
                    .note
                    .map(|n| n.trim().to_string())
                    .filter(|n| !n.is_empty());
                return Ok(AiResult { text, note });
            }
        }
    }

    Ok(AiResult {
        text: raw,
        note: None,
    })
}

pub async fn list_models(api_key: &str) -> Result<Vec<String>, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Missing Gemini API key.".into());
    }
    let url = format!("https://generativelanguage.googleapis.com/v1beta/models?key={key}");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    let parsed: ModelsListResponse = resp
        .json()
        .await
        .map_err(|e| format!("Invalid API response ({status}): {e}"))?;
    if !status.is_success() {
        let msg = parsed
            .error
            .and_then(|e| e.message)
            .unwrap_or_else(|| status.to_string());
        return Err(format!("Gemini error ({status}): {msg}"));
    }
    let mut models: Vec<String> = parsed
        .models
        .unwrap_or_default()
        .into_iter()
        .filter(|m| {
            m.supported_generation_methods
                .as_deref()
                .is_some_and(|ms| ms.iter().any(|x| x == "generateContent"))
        })
        .map(|m| m.name.trim_start_matches("models/").to_string())
        .filter(|n| n.starts_with("gemini"))
        .collect();
    // Put flash / lite models first for quick selection.
    models.sort_by_key(|n| {
        let tier = if n.contains("flash-lite") {
            0
        } else if n.contains("flash") {
            1
        } else {
            2
        };
        (tier, n.clone())
    });
    Ok(models)
}

pub async fn test_key(api_key: &str, model: &str) -> Result<String, String> {
    transform_text(api_key, model, "fix", "teh quick test", None)
        .await
        .map(|r| r.text)
}

#[derive(Deserialize, Default)]
struct AiLearnResponse {
    #[serde(default)]
    valid: Vec<String>,
    #[serde(default)]
    fixes: std::collections::HashMap<String, String>,
}

/// Inspect unknown words from a recent sentence so Neat can learn new vocabulary
/// (proper nouns, domain terms, Indonesian/English words) and recurring typos.
pub async fn analyze_words_for_learning(
    api_key: &str,
    model: &str,
    sentence: &str,
    unknown_words: &[String],
) -> Result<(Vec<String>, std::collections::HashMap<String, String>), String> {
    let key = api_key.trim();
    if key.is_empty() || unknown_words.is_empty() {
        return Ok((Vec::new(), std::collections::HashMap::new()));
    }
    let clean_model = model.trim().trim_start_matches("models/");
    let clean_model = if clean_model.is_empty() {
        crate::config::DEFAULT_GEMINI_MODEL
    } else {
        clean_model
    };

    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{clean_model}:generateContent?key={key}"
    );

    let prompt = format!(
        "You analyze typing in English and Indonesian. Given a sentence and unknown words, classify each unknown word into:\n\
        1. \"valid\": real words, proper nouns, app/brand names, Indonesian/English words, affix forms (ke-/di-/ter-/se-), or common slang that should be learned as valid vocabulary (preserve proper capitalization).\n\
        2. \"fixes\": ONLY unambiguous, completed typos (4+ letters, e.g. \"typijn\"->\"typing\", \"adnthe\"->\"and the\"). STRICTLY DO NOT include partial/unfinished prefixes that the user may have paused mid-word (e.g. skip \"rea\"->\"read\", \"sugges\"->\"suggestions\", \"sementar\"->\"sementara\"). Leave those out completely.\n\
        Reply with ONLY valid JSON: {{\"valid\":[],\"fixes\":{{}}}}. No markdown fences or commentary.\n\n\
        Sentence: {sentence}\n\
        Unknown words: {}",
        unknown_words.join(", ")
    );

    let body = serde_json::json!({
        "contents": [{ "role": "user", "parts": [{ "text": prompt }] }],
        "generationConfig": {
            "temperature": 0.1,
            "responseMimeType": "application/json"
        }
    });

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let resp = client
        .post(&url)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }

    let parsed: GeminiResponse = resp.json().await.map_err(|e| e.to_string())?;
    let raw = parsed
        .candidates
        .and_then(|mut c| c.pop())
        .and_then(|c| c.content)
        .and_then(|c| c.parts)
        .and_then(|parts| {
            parts
                .into_iter()
                .rev()
                .find(|p| p.thought != Some(true) && p.text.as_ref().is_some_and(|t| !t.trim().is_empty()))
                .and_then(|p| p.text)
        })
        .unwrap_or_default();

    let trimmed = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    let out: AiLearnResponse = serde_json::from_str(trimmed).map_err(|e| e.to_string())?;
    Ok((out.valid, out.fixes))
}
