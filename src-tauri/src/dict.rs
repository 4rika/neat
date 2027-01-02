use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

const EN_WORDS_RAW: &str = include_str!("../data/en_20k.txt");
const EN_CLEAN_RAW: &str = include_str!("../data/en_clean.txt");
const ID_WORDS_RAW: &str = include_str!("../data/id_words.txt");
const ID_COMMON_RAW: &str = include_str!("../data/id_common.txt");

// Extra casual Indonesian words so bilingual typing is never flagged as typos.
const ID_CASUAL: &[&str] = &[
    "aku", "kamu", "gw", "gue", "lo", "lu", "dia", "kita", "kami", "kalian", "mereka",
    "yang", "yg", "dan", "dengan", "dgn", "tidak", "gak", "ga", "nggak", "enggak",
    "udah", "udh", "sudah", "belum", "blm", "bisa", "bs", "mau", "ingin", "akan",
    "jadi", "jd", "jangan", "jgn", "karena", "krn", "kalau", "klo", "kalo", "klau",
    "tapi", "tp", "tetapi", "aja", "saja", "banget", "bgt", "biar", "dari", "dr",
    "sama", "sm", "gimana", "gmn", "kenapa", "knp", "apakah", "apa", "siapa", "kapan",
    "dimana", "bikin", "kasih", "coba", "tolong", "makasih", "terima", "selamat",
    "pagi", "siang", "sore", "malam", "besok", "kemarin", "hari", "ini", "itu",
    "sini", "situ", "sana", "bagus", "oke", "sip", "siap", "ya", "iya", "yuk",
    "dong", "deh", "sih", "nih", "tuh", "kok", "lah", "mah", "bapak", "ibu", "pak",
    "bu", "mas", "mbak", "kak", "bang", "bro", "kantor", "surat", "rapat", "jadwal",
    "kerja", "tugas", "data", "nanti", "dulu", "lagi", "juga", "emang", "memang",
    "muncul", "ketik", "ngetik", "mengetik", "rapikan", "dirapikan", "pilih",
    "klik", "pakai", "pake", "langsung", "perbaiki", "betul", "benar", "salah",
    "munculkan", "btw",
];

// Curated EN + ID high-frequency typos -> (replacement, confident_for_autofix).
const TYPO_MAP: &[(&str, &str, bool)] = &[
    ("teh", "the", true),
    ("hte", "the", true),
    ("adn", "and", true),
    ("nad", "and", true),
    ("taht", "that", true),
    ("tath", "that", true),
    ("wiht", "with", true),
    ("wtih", "with", true),
    ("waht", "what", true),
    ("whta", "what", true),
    ("jsut", "just", true),
    ("yuor", "your", true),
    ("yuo", "you", true),
    ("ahve", "have", true),
    ("hvae", "have", true),
    ("fomr", "from", true),
    ("thsi", "this", true),
    ("tihs", "this", true),
    ("shoudl", "should", true),
    ("woudl", "would", true),
    ("coudl", "could", true),
    ("becuase", "because", true),
    ("beacuse", "because", true),
    ("becasue", "because", true),
    ("recieve", "receive", true),
    ("receieve", "receive", true),
    ("beleive", "believe", true),
    ("seperate", "separate", true),
    ("definately", "definitely", true),
    ("definetly", "definitely", true),
    ("occured", "occurred", true),
    ("accomodate", "accommodate", true),
    ("untill", "until", true),
    ("wich", "which", true),
    ("whcih", "which", true),
    ("thier", "their", true),
    ("freind", "friend", true),
    ("tommorow", "tomorrow", true),
    ("tomorow", "tomorrow", true),
    ("bussiness", "business", true),
    ("adress", "address", true),
    ("goverment", "government", true),
    ("langauge", "language", true),
    ("langauage", "language", true),
    ("enviroment", "environment", true),
    ("mispelled", "misspelled", true),
    ("neccessary", "necessary", true),
    ("necesary", "necessary", true),
    ("sucessful", "successful", true),
    ("successfull", "successful", true),
    ("alot", "a lot", true),
    ("dont", "don't", true),
    ("doesnt", "doesn't", true),
    ("didnt", "didn't", true),
    ("cant", "can't", true),
    ("wont", "won't", true),
    ("isnt", "isn't", true),
    ("arent", "aren't", true),
    ("wasnt", "wasn't", true),
    ("werent", "weren't", true),
    ("hasnt", "hasn't", true),
    ("havent", "haven't", true),
    ("shouldnt", "shouldn't", true),
    ("wouldnt", "wouldn't", true),
    ("couldnt", "couldn't", true),
    ("youre", "you're", true),
    ("theyre", "they're", true),
    ("thats", "that's", true),
    ("whats", "what's", true),
    ("theres", "there's", true),
    ("ive", "I've", true),
    ("im", "I'm", false),
    ("typoe", "typo", true),
    ("tyep", "type", true),
    ("mesage", "message", true),
    ("messaeg", "message", true),
    ("writting", "writing", true),
    ("wrting", "writing", true),
    ("runing", "running", true),
    ("runnign", "running", true),
    ("geting", "getting", true),
    ("comign", "coming", true),
    ("goign", "going", true),
    ("doign", "doing", true),
    ("makign", "making", true),
    ("somethign", "something", true),
    ("anythign", "anything", true),
    ("everthing", "everything", true),
    ("probally", "probably", true),
    ("probaly", "probably", true),
    ("diffrent", "different", true),
    ("importnat", "important", true),
    ("impotant", "important", true),
    ("intresting", "interesting", true),
    ("exmaple", "example", true),
    ("exampel", "example", true),
    ("pleaes", "please", true),
    ("plase", "please", true),
    ("thnaks", "thanks", true),
    ("sory", "sorry", true),
    ("hlep", "help", true),
    ("helo", "hello", true),
    ("wrld", "world", true),
    ("wrold", "world", true),
    ("computr", "computer", true),
    ("keybord", "keyboard", true),
    ("keybaord", "keyboard", true),
    ("scren", "screen", true),
    ("winodws", "Windows", true),
    ("windwos", "Windows", true),
    ("probelm", "problem", true),
    ("porblem", "problem", true),
    ("suggestoin", "suggestion", true),
    ("sugestion", "suggestion", true),
    ("suggeston", "suggestion", true),
    ("transalte", "translate", true),
    ("tranlsate", "translate", true),
    ("corret", "correct", true),
    ("corect", "correct", true),
    ("correting", "correcting", true),
    ("acutal", "actual", true),
    ("actully", "actually", true),
    ("acutally", "actually", true),
    ("realy", "really", true),
    ("raelly", "really", true),
    ("alwasy", "always", true),
    ("alway", "always", true),
    ("befor", "before", true),
    ("beofre", "before", true),
    ("firts", "first", true),
    ("frist", "first", true),
    ("thign", "thing", true),
    ("thigns", "things", true),
    ("peopel", "people", true),
    ("poeple", "people", true),
    ("perosn", "person", true),
    ("wokr", "work", true),
    ("owrk", "work", true),
    ("tiem", "time", true),
    ("tmie", "time", true),
    ("knwo", "know", true),
    ("konw", "know", true),
    ("thnik", "think", true),
    ("htink", "think", true),
    ("liek", "like", true),
    ("lkie", "like", true),
    ("godo", "good", true),
    ("greta", "great", true),
    ("graet", "great", true),
    ("mkae", "make", true),
    ("maek", "make", true),
    ("tkae", "take", true),
    ("giev", "give", true),
    ("loko", "look", true),
    ("wnat", "want", true),
    ("watn", "want", true),
    ("nede", "need", true),
    ("olny", "only", true),
    ("onyl", "only", true),
    ("ebcause", "because", true),
    ("smae", "same", true),
    ("aslo", "also", true),
    ("alos", "also", true),
    ("wll", "will", true),
    ("wil", "will", true),
    ("cannt", "cannot", true),
    ("donw", "down", true),
    ("opne", "open", true),
    ("clsoe", "close", true),
    ("shwo", "show", true),
    ("hied", "hide", true),
    ("seach", "search", true),
    ("serach", "search", true),
    ("chekc", "check", true),
    ("chcek", "check", true),
    ("fiel", "file", true),
    ("flie", "file", true),
    ("fodler", "folder", true),
    ("floder", "folder", true),
    ("settigns", "settings", true),
    ("setings", "settings", true),
    ("versoin", "version", true),
    ("updaet", "update", true),
    ("udpate", "update", true),
    ("instal", "install", true),
    ("downlaod", "download", true),
    ("donwload", "download", true),
    ("uplaod", "upload", true),
    ("infromation", "information", true),
    ("informaiton", "information", true),
    ("anwer", "answer", true),
    ("awnser", "answer", true),
    ("expalin", "explain", true),
    ("undestand", "understand", true),
    ("understnad", "understand", true),
    ("remmeber", "remember", true),
    ("remeber", "remember", true),
    ("snetence", "sentence", true),
    ("sentance", "sentence", true),
    ("grammer", "grammar", true),
    ("gramar", "grammar", true),
    ("speling", "spelling", true),
    ("speeling", "spelling", true),
    // Common Indonesian typos
    ("yagn", "yang", true),
    ("ygna", "yang", true),
    ("tiadk", "tidak", true),
    ("tidka", "tidak", true),
    ("tdiak", "tidak", true),
    ("tidaak", "tidak", true),
    ("sudha", "sudah", true),
    ("sdauh", "sudah", true),
    ("sudaah", "sudah", true),
    ("denagn", "dengan", true),
    ("dnegna", "dengan", true),
    ("dengna", "dengan", true),
    ("utnuk", "untuk", true),
    ("untku", "untuk", true),
    ("bsia", "bisa", true),
    ("kmau", "kamu", true),
    ("syaa", "saya", true),
    ("jangna", "jangan", true),
    ("jagnan", "jangan", true),
    ("beulm", "belum", true),
    ("bleum", "belum", true),
    ("seprti", "seperti", true),
    ("seperit", "seperti", true),
    ("sebleum", "sebelum", true),
    ("skearang", "sekarang", true),
    ("sekrang", "sekarang", true),
    ("sekarnag", "sekarang", true),
    ("selmat", "selamat", true),
    ("terimaksih", "terimakasih", true),
    ("terimakasi", "terimakasih", true),
    ("baahsa", "bahasa", true),
    ("bahsa", "bahasa", true),
    ("indonseia", "Indonesia", true),
    ("indonsia", "Indonesia", true),
    ("apliaksi", "aplikasi", true),
    ("apliksi", "aplikasi", true),
    ("kompuer", "komputer", true),
    ("pengatruan", "pengaturan", true),
    ("tampialn", "tampilan", true),
    ("tulisna", "tulisan", true),
    ("menegtik", "mengetik", true),
    ("muncil", "muncul", true),
    ("munucl", "muncul", true),
    ("perbakii", "perbaiki", true),
    ("memebrikan", "memberikan", true),
    ("mengguanakn", "menggunakan", true),
    ("benra", "benar", true),
    ("slaah", "salah", true),
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub original: String,
    pub candidates: Vec<String>,
    /// True only for unambiguous typo corrections (never for prefix predictions).
    pub confident: bool,
    pub is_typo: bool,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct LearnedEntry {
    display: String,
    count: u32,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct LearnedData {
    /// lowercased word -> display casing + frequency
    words: HashMap<String, LearnedEntry>,
    /// "prev\tnext" (lowercased) -> frequency
    bigrams: HashMap<String, u32>,
    /// AI-discovered personal typo -> correction rules
    #[serde(default)]
    fixes: HashMap<String, String>,
}

pub const OPTIONAL_LANGS: &[(&str, &str)] = &[
    ("ms", "Melayu"),
    ("es", "Español"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("pt", "Português"),
    ("it", "Italiano"),
    ("nl", "Nederlands"),
    ("tr", "Türkçe"),
    ("vi", "Tiếng Việt"),
];

pub struct Dictionary {
    /// Sorted slice into static `EN_CLEAN_RAW` (134k+ words, ~2 MB RAM total, zero per-word heap alloc).
    en_all: Vec<&'static str>,
    en_rank: HashMap<String, usize>,
    id_rank: HashMap<String, usize>,
    extra_ranks: HashMap<String, usize>,
    id_skip: HashSet<String>,
    /// Alphabetically sorted (word, best_rank) for O(log N) prefix autocomplete.
    prefix_index: Vec<(String, usize)>,
    typo_map: HashMap<&'static str, (&'static str, bool)>,
    custom_allow: HashSet<String>,
    custom_map: HashMap<String, String>,
    custom_mtime: Option<std::time::SystemTime>,
    learned: LearnedData,
    learned_dirty: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomEntry {
    pub key: String,
    pub value: String,
    pub kind: String,
}

fn classify_custom_entry(key: &str, value: &str) -> &'static str {
    if value.is_empty() {
        "word"
    } else if key.starts_with(';') {
        "snippet"
    } else {
        "fix"
    }
}

fn parse_custom_entries(raw: &str) -> Vec<CustomEntry> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((bad, good)) = trimmed.split_once('=') {
            let k = bad.trim();
            let v = good.trim();
            if !k.is_empty() && !v.is_empty() {
                out.push(CustomEntry {
                    key: k.to_string(),
                    value: v.to_string(),
                    kind: classify_custom_entry(k, v).to_string(),
                });
            }
        } else {
            out.push(CustomEntry {
                key: trimmed.to_string(),
                value: String::new(),
                kind: "word".to_string(),
            });
        }
    }
    out.reverse();
    out
}

fn upsert_custom_text(existing: &str, key: &str, value: &str) -> String {
    let target_lower = key.to_ascii_lowercase();
    let new_line = if value.is_empty() {
        key.to_string()
    } else {
        format!("{key}={value}")
    };
    let mut lines: Vec<String> = Vec::new();
    let mut replaced = false;
    for line in existing.lines() {
        let t = line.trim();
        let matches = !t.is_empty()
            && !t.starts_with('#')
            && match t.split_once('=') {
                Some((k, _)) => k.trim().to_ascii_lowercase() == target_lower,
                None => t.to_ascii_lowercase() == target_lower,
            };
        if matches {
            if !replaced {
                lines.push(new_line.clone());
                replaced = true;
            }
        } else {
            lines.push(line.to_string());
        }
    }
    if !replaced {
        lines.push(new_line);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

fn remove_custom_text(existing: &str, key: &str) -> String {
    let target_lower = key.to_ascii_lowercase();
    let lines: Vec<&str> = existing
        .lines()
        .filter(|line| {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                return true;
            }
            match t.split_once('=') {
                Some((k, _)) => k.trim().to_ascii_lowercase() != target_lower,
                None => t.to_ascii_lowercase() != target_lower,
            }
        })
        .collect();
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

pub fn dicts_dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("Neat").join("dicts")
}

pub fn custom_dict_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("Neat").join("custom_words.txt")
}

pub fn learned_dict_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("Neat").join("learned.json")
}

pub fn ensure_custom_dict_file() -> Result<PathBuf, String> {
    let path = custom_dict_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create dir: {e}"))?;
    }
    if !path.exists() {
        let template = "\
# Neat Custom Dictionary (one entry per line)
# Add a word to skip it:
#   Tauri
#   AcmeCorp
# Add typo=replacement for custom auto-correction:
#   gh=GitHub
# Or add a ;snippet for instant text expansion (+ Space):
#   ;ty=Thank you so much!
";
        std::fs::write(&path, template).map_err(|e| format!("Failed to create file: {e}"))?;
    }
    Ok(path)
}

impl Dictionary {
    pub fn load() -> Self {
        let mut typo_map: HashMap<&'static str, (&'static str, bool)> = HashMap::new();
        for &(bad, good, conf) in TYPO_MAP {
            typo_map.insert(bad, (good, conf));
        }

        let en_all: Vec<&'static str> = EN_CLEAN_RAW
            .lines()
            .filter(|w| !w.is_empty())
            .collect();

        let has_en = |w: &str| en_all.binary_search(&w).is_ok();

        let mut en_rank = HashMap::with_capacity(16_000);
        // Only keep frequency-ranked English words verified by our clean 134k list
        // (automatically purges web-crawl typos like "accomodation" from en_20k.txt).
        for (i, line) in EN_WORDS_RAW.lines().enumerate().take(20_000) {
            let w = line.trim().to_ascii_lowercase();
            if w.len() < 2 || !w.is_ascii() || !has_en(&w) {
                continue;
            }
            if let Some(&(_, true)) = typo_map.get(w.as_str()) {
                continue;
            }
            en_rank.entry(w).or_insert(i);
        }

        let mut id_rank = HashMap::with_capacity(12_000);
        for (i, line) in ID_WORDS_RAW.lines().enumerate().take(15_000) {
            let w = line.trim().to_ascii_lowercase();
            if w.len() < 2 || !w.is_ascii() {
                continue;
            }
            if let Some(&(_, true)) = typo_map.get(w.as_str()) {
                continue;
            }
            id_rank.entry(w).or_insert(i);
        }

        let mut id_skip = HashSet::with_capacity(1_000);
        for line in ID_COMMON_RAW.lines() {
            let w = line.trim().to_ascii_lowercase();
            if !w.is_empty() {
                id_skip.insert(w);
            }
        }
        for &w in ID_CASUAL {
            id_skip.insert(w.to_string());
        }

        // Build sorted prefix index combining EN + ID words with their best rank.
        let mut merged: HashMap<String, usize> = HashMap::with_capacity(en_rank.len() + id_rank.len());
        for (k, &r) in &en_rank {
            merged.insert(k.clone(), r);
        }
        for (k, &r) in &id_rank {
            merged
                .entry(k.clone())
                .and_modify(|cur| *cur = (*cur).min(r))
                .or_insert(r);
        }
        let mut prefix_index: Vec<(String, usize)> = merged.into_iter().collect();
        prefix_index.sort_unstable_by(|a, b| a.0.cmp(&b.0));

        let learned = load_learned();

        let mut d = Self {
            en_all,
            en_rank,
            id_rank,
            extra_ranks: HashMap::new(),
            id_skip,
            prefix_index,
            typo_map,
            custom_allow: HashSet::new(),
            custom_map: HashMap::new(),
            custom_mtime: None,
            learned,
            learned_dirty: 0,
        };
        let _ = d.reload_custom();
        d
    }

    pub fn load_extra_langs(&mut self, enabled_langs: &[String]) {
        self.extra_ranks.clear();
        let dir = dicts_dir();
        for code in enabled_langs {
            let c = code.trim().to_ascii_lowercase();
            if c == "en" || c == "id" {
                continue;
            }
            if !OPTIONAL_LANGS.iter().any(|(lc, _)| *lc == c) {
                continue;
            }
            let path = dir.join(format!("{c}.txt"));
            let Ok(raw) = std::fs::read_to_string(&path) else {
                continue;
            };
            for (i, line) in raw.lines().enumerate().take(15_000) {
                let w = line.split_whitespace().next().unwrap_or("").trim().to_ascii_lowercase();
                if w.len() < 2 || w.len() > 26 || !w.is_ascii() || !w.bytes().all(|b| b.is_ascii_alphabetic()) {
                    continue;
                }
                self.extra_ranks
                    .entry(w)
                    .and_modify(|cur| *cur = (*cur).min(i))
                    .or_insert(i);
            }
        }
        self.rebuild_prefix_index();
    }

    fn rebuild_prefix_index(&mut self) {
        let mut merged: HashMap<String, usize> =
            HashMap::with_capacity(self.en_rank.len() + self.id_rank.len() + self.extra_ranks.len());
        for (k, &r) in &self.en_rank {
            merged.insert(k.clone(), r);
        }
        for (k, &r) in &self.id_rank {
            merged
                .entry(k.clone())
                .and_modify(|cur| *cur = (*cur).min(r))
                .or_insert(r);
        }
        for (k, &r) in &self.extra_ranks {
            merged
                .entry(k.clone())
                .and_modify(|cur| *cur = (*cur).min(r))
                .or_insert(r);
        }
        let mut idx: Vec<(String, usize)> = merged.into_iter().collect();
        idx.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        self.prefix_index = idx;
    }

    pub fn custom_mtime(&self) -> Option<std::time::SystemTime> {
        self.custom_mtime
    }

    /// Reads custom_words.txt only if its mtime changed (call outside mutex to avoid blocking hooks).
    pub fn check_custom_file_update(
        prev_mtime: Option<std::time::SystemTime>,
    ) -> Option<(Option<std::time::SystemTime>, String)> {
        let path = custom_dict_path();
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if mtime == prev_mtime {
            return None;
        }
        let raw = std::fs::read_to_string(&path).unwrap_or_default();
        Some((mtime, raw))
    }

    /// Pure in-memory swap of parsed custom words/snippets (microseconds, zero disk I/O).
    pub fn apply_custom_raw(&mut self, raw: &str, mtime: Option<std::time::SystemTime>) -> usize {
        self.custom_allow.clear();
        self.custom_map.clear();
        self.custom_mtime = mtime;
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((bad, good)) = trimmed.split_once('=') {
                let k = bad.trim().to_ascii_lowercase();
                let v = good.trim().to_string();
                if !k.is_empty() && !v.is_empty() {
                    self.custom_map.insert(k, v);
                }
            } else {
                self.custom_allow.insert(trimmed.to_ascii_lowercase());
            }
        }
        self.custom_allow.len() + self.custom_map.len()
    }

    pub fn reload_custom(&mut self) -> usize {
        let path = custom_dict_path();
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let raw = std::fs::read_to_string(&path).unwrap_or_default();
        self.apply_custom_raw(&raw, mtime)
    }

    pub fn list_custom_entries(&self) -> Vec<CustomEntry> {
        let raw = std::fs::read_to_string(custom_dict_path()).unwrap_or_default();
        parse_custom_entries(&raw)
    }

    pub fn upsert_custom_entry(
        &mut self,
        trigger: &str,
        result: &str,
    ) -> Result<Vec<CustomEntry>, String> {
        let key = trigger.trim().replace(['\r', '\n'], "");
        let val = result.trim().replace(['\r', '\n'], " ");
        if key.is_empty() {
            return Err("Enter a word or shortcut.".into());
        }
        if key.contains('=') {
            return Err("Trigger cannot contain '='.".into());
        }
        if key.contains(' ') {
            return Err("Trigger cannot contain spaces.".into());
        }
        if val.is_empty() {
            if key.len() < 2
                || key.len() > 28
                || !key.bytes().all(|b| b.is_ascii_alphabetic() || b == b'\'')
            {
                return Err("Single words must be 2–28 letters.".into());
            }
        } else if key.len() > 28 {
            return Err("Shortcut is too long (max 28 chars).".into());
        }

        let path = ensure_custom_dict_file()?;
        let existing = std::fs::read_to_string(&path).unwrap_or_default();
        let updated = upsert_custom_text(&existing, &key, &val);
        std::fs::write(&path, &updated).map_err(|e| format!("Failed to save entry: {e}"))?;
        if val.is_empty() {
            self.learned.fixes.remove(&key.to_ascii_lowercase());
        }
        self.reload_custom();
        Ok(parse_custom_entries(&updated))
    }

    pub fn remove_custom_entry(&mut self, trigger: &str) -> Result<Vec<CustomEntry>, String> {
        let key = trigger.trim();
        if key.is_empty() {
            return Ok(self.list_custom_entries());
        }
        let path = ensure_custom_dict_file()?;
        let existing = std::fs::read_to_string(&path).unwrap_or_default();
        let updated = remove_custom_text(&existing, key);
        std::fs::write(&path, &updated).map_err(|e| format!("Failed to remove entry: {e}"))?;
        self.reload_custom();
        Ok(parse_custom_entries(&updated))
    }

    /// Persist a word to custom_words.txt and allow it immediately in memory.
    /// Returns true if the word was newly added (or a learned fix was cleared).
    pub fn add_custom_allow(&mut self, raw: &str) -> Result<bool, String> {
        let clean = raw.trim();
        if clean.len() < 2
            || clean.len() > 28
            || !clean.bytes().all(|b| b.is_ascii_alphabetic() || b == b'\'')
        {
            return Ok(false);
        }
        let lower = clean.to_ascii_lowercase();
        let removed_fix = self.learned.fixes.remove(&lower).is_some();
        let inserted = self.custom_allow.insert(lower.clone());

        let path = ensure_custom_dict_file()?;
        let existing = std::fs::read_to_string(&path).unwrap_or_default();
        let already_in_file = existing.lines().any(|line| {
            let t = line.trim();
            !t.is_empty()
                && !t.starts_with('#')
                && !t.contains('=')
                && t.eq_ignore_ascii_case(&lower)
        });
        if !already_in_file {
            let mut content = existing;
            if !content.is_empty() && !content.ends_with('\n') {
                content.push('\n');
            }
            content.push_str(clean);
            content.push('\n');
            std::fs::write(&path, content).map_err(|e| format!("Failed to save word: {e}"))?;
            self.custom_mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        }
        Ok(inserted || removed_fix)
    }

    /// Record a word the user typed or accepted so Neat adapts to personal vocabulary and pairs.
    /// Returns true when the dirty threshold is reached and caller should flush asynchronously.
    pub fn learn_word(&mut self, prev_word: Option<&str>, word: &str) -> bool {
        let clean = word.trim();
        if clean.len() < 3 || clean.len() > 28 {
            return false;
        }
        // Never record anything with digits/symbols (guards passwords, emails, tokens) or ALL-CAPS.
        if !clean.bytes().all(|b| b.is_ascii_alphabetic() || b == b'\'') {
            return false;
        }
        if clean.bytes().all(|b| b.is_ascii_uppercase()) {
            return false;
        }
        let lower = clean.to_ascii_lowercase();
        // Don't learn known typos.
        if self.typo_map.contains_key(lower.as_str()) {
            return false;
        }

        let entry = self
            .learned
            .words
            .entry(lower.clone())
            .or_insert_with(|| LearnedEntry {
                display: clean.to_string(),
                count: 0,
            });
        entry.count = entry.count.saturating_add(1);
        // Preserve proper-noun capitalization if user consistently capitalizes it.
        if clean.bytes().next().is_some_and(|b| b.is_ascii_uppercase()) && entry.count <= 3 {
            entry.display = clean.to_string();
        }

        if let Some(prev) = prev_word {
            let p = prev.trim().to_ascii_lowercase();
            if p.len() >= 2 && p.bytes().all(|b| b.is_ascii_alphabetic()) {
                let key = format!("{p}\t{lower}");
                let c = self.learned.bigrams.entry(key).or_insert(0);
                *c = c.saturating_add(1);
            }
        }

        // Keep memory & disk tiny.
        if self.learned.words.len() > 5_000 {
            self.learned.words.retain(|_, v| v.count > 1);
        }
        if self.learned.bigrams.len() > 3_000 {
            self.learned.bigrams.retain(|_, v| *v > 1);
        }

        self.learned_dirty += 1;
        self.learned_dirty >= 5
    }

    /// True if the word is already known (static EN/ID/extra packs, custom allow, or trusted learned >= 5x).
    pub fn is_known_word(&self, raw: &str) -> bool {
        let w = raw.trim();
        if w.starts_with(';') || w.len() < 3 || !w.bytes().all(|b| b.is_ascii_alphabetic() || b == b'\'') {
            return true;
        }
        if w.bytes().all(|b| b.is_ascii_uppercase()) {
            return true;
        }
        let lower = w.to_ascii_lowercase();
        self.has_english(&lower)
            || self.en_rank.contains_key(&lower)
            || self.id_rank.contains_key(&lower)
            || self.extra_ranks.contains_key(&lower)
            || self.id_skip.contains(&lower)
            || self.custom_allow.contains(&lower)
            || self.learned.words.get(&lower).is_some_and(|e| e.count >= 5)
    }

    #[inline]
    fn has_english(&self, lower: &str) -> bool {
        self.en_all.binary_search(&lower).is_ok()
    }

    /// Absorb words & typo corrections discovered by Gemini from recent user sentences.
    pub fn apply_ai_learning(
        &mut self,
        valid_words: &[String],
        fixes: &HashMap<String, String>,
    ) -> bool {
        let mut changed = false;
        for w in valid_words {
            let clean = w.trim();
            if clean.len() < 3 || clean.len() > 28 {
                continue;
            }
            if !clean.bytes().all(|b| b.is_ascii_alphabetic() || b == b'\'') {
                continue;
            }
            let lower = clean.to_ascii_lowercase();
            let entry = self
                .learned
                .words
                .entry(lower)
                .or_insert_with(|| LearnedEntry {
                    display: clean.to_string(),
                    count: 0,
                });
            // Mark AI-confirmed word immediately trusted (count >= 5).
            if entry.count < 5 {
                entry.count = 5;
                entry.display = clean.to_string();
                changed = true;
            }
        }
        for (bad, good) in fixes {
            let k = bad.trim().to_ascii_lowercase();
            let v = good.trim().to_string();
            let v_lower = v.to_ascii_lowercase();
            // Reject unfinished prefixes (e.g. "rea" -> "read", "sugges" -> "suggestions")
            // so partial words typed mid-pause never pollute auto-fix rules.
            let is_partial_prefix = !v.contains(' ')
                && v_lower.starts_with(&k)
                && v_lower.len() >= k.len() + 2;
            if k.len() >= 4
                && !v.is_empty()
                && !is_partial_prefix
                && !k.eq_ignore_ascii_case(&v)
                && k.bytes().all(|b| b.is_ascii_alphabetic() || b == b'\'')
                && !self.en_rank.contains_key(&k)
                && !self.id_rank.contains_key(&k)
                && !self.extra_ranks.contains_key(&k)
                && !self.id_skip.contains(&k)
                && self.learned.fixes.insert(k, v).is_none()
            {
                changed = true;
            }
        }
        if self.learned.fixes.len() > 1_000 {
            let keys: Vec<String> = self.learned.fixes.keys().take(200).cloned().collect();
            for k in keys {
                self.learned.fixes.remove(&k);
            }
        }
        changed
    }

    /// Passively learn clean words from an applied AI rewrite/translation.
    pub fn learn_from_text(&mut self, text: &str) -> bool {
        let mut changed = false;
        let mut prev: Option<String> = None;
        for token in text.split(|c: char| !c.is_ascii_alphabetic() && c != '\'') {
            if token.len() >= 3 && token.len() <= 28 {
                let _ = self.learn_word(prev.as_deref(), token);
                changed = true;
                prev = Some(token.to_string());
            } else {
                prev = None;
            }
        }
        changed
    }

    pub fn snapshot_learned_json(&mut self) -> Option<String> {
        self.learned_dirty = 0;
        serde_json::to_string(&self.learned).ok()
    }

    pub fn learned_count(&self) -> usize {
        self.learned.words.len() + self.learned.fixes.len()
    }

    pub fn clear_learned(&mut self) {
        self.learned.words.clear();
        self.learned.bigrams.clear();
        self.learned.fixes.clear();
        self.learned_dirty = 0;
        let _ = std::fs::remove_file(learned_dict_path());
    }

    pub fn list_learned_fixes(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self
            .learned
            .fixes
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    pub fn remove_learned_fix(&mut self, bad: &str) -> bool {
        let k = bad.trim().to_ascii_lowercase();
        let removed = self.learned.fixes.remove(&k).is_some();
        if removed {
            if let Some(json) = self.snapshot_learned_json() {
                write_learned_json(&json);
            }
        }
        removed
    }

    /// Exports custom_words.txt + learned.json (NEVER includes config.json / API key).
    pub fn export_backup_json(&self) -> Result<String, String> {
        let custom_words = std::fs::read_to_string(custom_dict_path()).unwrap_or_default();
        let bundle = serde_json::json!({
            "version": 1,
            "customWords": custom_words,
            "learned": self.learned,
        });
        serde_json::to_string_pretty(&bundle).map_err(|e| format!("Export failed: {e}"))
    }

    /// Merges a backup JSON into custom_words.txt and learned.json safely without losing existing entries.
    pub fn import_backup_json(&mut self, raw: &str) -> Result<(usize, usize), String> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct BackupBundle {
            #[serde(default)]
            custom_words: String,
            #[serde(default)]
            learned: LearnedData,
        }
        let parsed: BackupBundle =
            serde_json::from_str(raw).map_err(|e| format!("Invalid backup file: {e}"))?;

        let mut custom_added = 0usize;
        if !parsed.custom_words.trim().is_empty() {
            let path = ensure_custom_dict_file()?;
            let mut existing = std::fs::read_to_string(&path).unwrap_or_default();
            let mut seen: HashSet<String> = existing
                .lines()
                .map(|l| l.trim().to_ascii_lowercase())
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .collect();
            for line in parsed.custom_words.lines() {
                let t = line.trim();
                if t.is_empty() || t.starts_with('#') {
                    continue;
                }
                if seen.insert(t.to_ascii_lowercase()) {
                    if !existing.is_empty() && !existing.ends_with('\n') {
                        existing.push('\n');
                    }
                    existing.push_str(t);
                    existing.push('\n');
                    custom_added += 1;
                }
            }
            std::fs::write(&path, existing).map_err(|e| format!("Failed writing custom dict: {e}"))?;
            let _ = self.reload_custom();
        }

        let mut learned_added = 0usize;
        for (k, v) in parsed.learned.words {
            if let Some(cur) = self.learned.words.get_mut(&k) {
                cur.count = cur.count.max(v.count);
            } else {
                self.learned.words.insert(k, v);
                learned_added += 1;
            }
        }
        for (k, c) in parsed.learned.bigrams {
            self.learned
                .bigrams
                .entry(k)
                .and_modify(|cur| *cur = (*cur).max(c))
                .or_insert(c);
        }
        for (k, v) in parsed.learned.fixes {
            if let std::collections::hash_map::Entry::Vacant(e) = self.learned.fixes.entry(k) {
                e.insert(v);
                learned_added += 1;
            }
        }
        if let Some(json) = self.snapshot_learned_json() {
            write_learned_json(&json);
        }
        Ok((custom_added, learned_added))
    }

    fn effective_score(&self, cand_lower: &str, base_rank: usize, prev_lower: Option<&str>) -> i64 {
        let mut score = base_rank as i64;
        if let Some(le) = self.learned.words.get(cand_lower) {
            // Frequent personal words rise sharply to the top.
            score -= (le.count.min(40) as i64) * 350;
        }
        if let Some(prev) = prev_lower {
            let key = format!("{prev}\t{cand_lower}");
            if let Some(&bc) = self.learned.bigrams.get(&key) {
                score -= (bc.min(20) as i64) * 900;
            }
        }
        score
    }

    fn display_for(&self, original: &str, cand_lower: &str) -> String {
        if let Some(le) = self.learned.words.get(cand_lower) {
            if le.display.bytes().any(|b| b.is_ascii_uppercase()) {
                return le.display.clone();
            }
        }
        apply_case(original, cand_lower)
    }

    /// Fast 0ms offline grammar & split-word checks on `(prev_word, word)`:
    /// 1) Duplicate consecutive word (`the the` -> `the`)
    /// 2) English `a`/`an` mismatch (`a email` -> `an email`, `a hour` -> `an hour`)
    /// 3) Early-Space split words (`wit h` -> `with`, `tha t` -> `that`, `tida k` -> `tidak`, `terkend ala` -> `terkendala`)
    pub fn check_phrase_grammar(&self, prev: &str, word: &str) -> Option<Suggestion> {
        let p = prev.trim();
        let w = word.trim();
        if p.is_empty() || w.is_empty() || !w.bytes().all(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        let pl = p.to_ascii_lowercase();
        let wl = w.to_ascii_lowercase();

        // 1. Duplicate word (skip valid Indonesian reduplications like "orang orang" or "sama sama",
        //    while still catching English duplicates like "the the" even if movie-subtitle lists contain "the").
        let is_id_redup = self
            .id_rank
            .get(&wl)
            .is_some_and(|&idr| self.en_rank.get(&wl).is_none_or(|&enr| idr < enr && idr < 10_200));
        if pl == wl && wl.len() >= 2 && self.has_english(&wl) && !is_id_redup {
            return Some(Suggestion {
                original: format!("{p} {w}"),
                candidates: vec![p.to_string()],
                confident: true,
                is_typo: true,
            });
        }

        // 2. Indefinite article a/an mismatch before a known English word (len >= 3).
        if (pl == "a" || pl == "an") && wl.len() >= 3 && self.has_english(&wl) {
            let desired = if starts_with_vowel_sound(&wl) { "an" } else { "a" };
            if desired != pl {
                let fixed_article = if p.bytes().next().is_some_and(|b| b.is_ascii_uppercase()) {
                    if desired == "an" { "An" } else { "A" }
                } else {
                    desired
                };
                return Some(Suggestion {
                    original: format!("{p} {w}"),
                    candidates: vec![format!("{fixed_article} {w}")],
                    confident: true,
                    is_typo: true,
                });
            }
        }

        // 3. Early-Space split word (fast typing hits Space 1-3 letters before word finishes).
        if pl.len() >= 2 && pl.bytes().all(|b| b.is_ascii_alphabetic()) {
            const COMMON_2: &[&str] = &[
                "am", "an", "as", "at", "be", "by", "do", "go", "he", "hi", "if", "in", "is",
                "it", "me", "my", "no", "of", "oh", "ok", "on", "or", "so", "to", "up", "us",
                "we", "di", "ke", "ya", "yg", "ga", "tp", "jd", "dr", "sm", "bs", "lg", "kl",
                "gw", "lo", "lu", "ku", "mu", "si", "ni", "tu", "bu",
            ];
            let is_real = |s: &str| -> bool {
                if s.len() == 2 {
                    return COMMON_2.contains(&s) || self.custom_allow.contains(s);
                }
                self.en_rank.get(s).is_some_and(|&r| r < 4_000)
                    || self.id_rank.get(s).is_some_and(|&r| r < 4_000)
                    || self.extra_ranks.get(s).is_some_and(|&r| r < 4_000)
                    || self.id_skip.contains(s)
                    || self.custom_allow.contains(s)
                    || (s.len() >= 4 && self.has_english(s))
                    || self.learned.words.get(s).is_some_and(|e| e.count >= 5)
            };
            let allow_merge = if wl.len() == 1 {
                // No single letter except "a"/"i" is a standalone EN/ID word;
                // for "a"/"i", only merge if the preceding fragment isn't a valid word itself.
                (wl != "a" && wl != "i") || !is_real(&pl)
            } else {
                // For 2+ letter second fragment, at least one half must be unknown so real phrases stay untouched.
                !is_real(&pl) || !is_real(&wl)
            };
            if allow_merge {
                let merged = format!("{pl}{wl}");
                let valid_merged = self.lookup_rank(&merged).is_some()
                    || (merged.len() >= 5 && self.has_english(&merged));
                if valid_merged {
                    let fixed = self.display_for(p, &merged);
                    return Some(Suggestion {
                        original: format!("{p} {w}"),
                        candidates: vec![fixed],
                        confident: true,
                        is_typo: true,
                    });
                }
            }
        }

        None
    }

    pub fn suggest(&self, raw: &str, prev_word: Option<&str>) -> Option<Suggestion> {
        let word = raw.trim();
        if word.len() < 2 || word.len() > 28 {
            return None;
        }
        // Snippet / text expansion trigger (e.g. ";ty=Thank you so much!" in custom_words.txt).
        if word.starts_with(';') {
            let lower = word.to_ascii_lowercase();
            if let Some(expansion) = self.custom_map.get(&lower) {
                return Some(Suggestion {
                    original: word.to_string(),
                    candidates: vec![expansion.clone()],
                    confident: true,
                    is_typo: false,
                });
            }
            return None;
        }
        if !word
            .bytes()
            .all(|b| b.is_ascii_alphabetic() || b == b'\'')
        {
            return None;
        }
        if word.len() >= 2 && word.bytes().all(|b| b.is_ascii_uppercase()) {
            return None;
        }

        let lower = word.to_ascii_lowercase();
        let prev_lower = prev_word
            .map(|p| p.trim().to_ascii_lowercase())
            .filter(|p| !p.is_empty());

        // 1. User's custom typo=replacement wins first.
        if let Some(fix) = self.custom_map.get(&lower) {
            let replacement = apply_case(word, fix);
            if replacement != word {
                return Some(Suggestion {
                    original: word.to_string(),
                    candidates: vec![replacement],
                    confident: true,
                    is_typo: true,
                });
            }
            return None;
        }
        if self.custom_allow.contains(&lower) {
            return None;
        }

        // 1b. AI-learned personal typo fixes win next (0ms offline).
        if let Some(fix) = self.learned.fixes.get(&lower) {
            let replacement = apply_case(word, fix);
            if replacement != word {
                let mut candidates = vec![replacement];
                self.append_prefix_candidates(word, &lower, prev_lower.as_deref(), &mut candidates, 3);
                return Some(Suggestion {
                    original: word.to_string(),
                    candidates,
                    confident: true,
                    is_typo: true,
                });
            }
            return None;
        }

        // 2. Curated EN + ID typo map wins next.
        if let Some(&(fix, conf)) = self.typo_map.get(lower.as_str()) {
            let primary = apply_case(word, fix);
            if primary != word {
                let mut candidates = vec![primary];
                // Fill up to 3 total with prefix or edit-1 neighbors for flexibility.
                self.append_prefix_candidates(word, &lower, prev_lower.as_deref(), &mut candidates, 3);
                return Some(Suggestion {
                    original: word.to_string(),
                    candidates,
                    confident: conf,
                    is_typo: true,
                });
            }
            return None;
        }

        // 3. Complete valid word check:
        //    Always stay silent on casual ID, custom allowed, trusted learned >= 5x, or top-1200 common words.
        //    For rarer short words that are also prefixes of much more common words (e.g. "ama", "trans"),
        //    still offer predictive prefix completions (never auto-fixed!).
        let own_rank = self.lookup_rank(&lower).map(|(_, r)| r);
        let in_ext = self.has_english(&lower);
        let skip_always = self.id_skip.contains(&lower)
            || self.learned.words.get(&lower).is_some_and(|e| e.count >= 5)
            || own_rank.is_some_and(|r| r < 1_200)
            || (in_ext && lower.len() >= 6);
        if skip_always {
            return None;
        }

        if own_rank.is_some() || in_ext {
            if lower.len() >= 3 && !lower.contains('\'') {
                let mut prefix_cands: Vec<String> = Vec::with_capacity(3);
                self.append_prefix_candidates(word, &lower, prev_lower.as_deref(), &mut prefix_cands, 3);
                if !prefix_cands.is_empty() {
                    return Some(Suggestion {
                        original: word.to_string(),
                        candidates: prefix_cands,
                        confident: false,
                        is_typo: false,
                    });
                }
            }
            return None;
        }

        if lower.len() < 3 || lower.contains('\'') {
            return None;
        }

        // 4. Predictive prefix autocomplete (e.g., "ama" -> amazing, amaze, amateur).
        // Fast O(log N) binary search; skip expensive typo search if we already have 3 prefix hits!
        let mut prefix_cands: Vec<String> = Vec::with_capacity(3);
        self.append_prefix_candidates(word, &lower, prev_lower.as_deref(), &mut prefix_cands, 3);
        if prefix_cands.len() >= 3 {
            return Some(Suggestion {
                original: word.to_string(),
                candidates: prefix_cands,
                confident: false,
                is_typo: false,
            });
        }

        // 5. Typo correction (fast edit-1, then Harper fallback only when needed).
        let (typo_cands, typo_confident) = self.find_typo_candidates(word, &lower, prev_lower.as_deref());

        if !prefix_cands.is_empty() {
            let mut out = prefix_cands;
            for tc in typo_cands {
                if out.len() >= 3 {
                    break;
                }
                if !out.iter().any(|x| x.eq_ignore_ascii_case(&tc)) {
                    out.push(tc);
                }
            }
            return Some(Suggestion {
                original: word.to_string(),
                candidates: out,
                confident: false,
                is_typo: false,
            });
        }

        if !typo_cands.is_empty() {
            return Some(Suggestion {
                original: word.to_string(),
                candidates: typo_cands,
                confident: typo_confident,
                is_typo: true,
            });
        }

        None
    }

    /// Smartphone-keyboard suggestion bar: ALWAYS shows a pill while inside a word (len >= 2),
    /// even when already spelled correctly. Never sets `confident: true` on valid/unknown words
    /// so Space won't auto-replace unless the user explicitly picks a chip.
    pub fn suggest_bar(&self, raw: &str, prev_word: Option<&str>) -> Option<Suggestion> {
        if let Some(s) = self.suggest(raw, prev_word) {
            return Some(s);
        }
        let word = raw.trim();
        if word.len() < 2 || word.len() > 28 {
            return None;
        }
        if word.starts_with(';')
            || !word
                .bytes()
                .all(|b| b.is_ascii_alphabetic() || b == b'\'')
        {
            return None;
        }
        if word.len() >= 2 && word.bytes().all(|b| b.is_ascii_uppercase()) {
            return None;
        }

        let lower = word.to_ascii_lowercase();
        let prev_lower = prev_word
            .map(|p| p.trim().to_ascii_lowercase())
            .filter(|p| !p.is_empty());

        let mut candidates = vec![word.to_string()];
        if lower.len() >= 2 && !lower.contains('\'') {
            self.append_prefix_candidates(word, &lower, prev_lower.as_deref(), &mut candidates, 3);
        }
        let unknown = !self.is_known_word(&lower);
        Some(Suggestion {
            original: word.to_string(),
            candidates,
            confident: false,
            is_typo: unknown,
        })
    }

    fn append_prefix_candidates(
        &self,
        original: &str,
        lower: &str,
        prev_lower: Option<&str>,
        out: &mut Vec<String>,
        limit: usize,
    ) {
        let mut scored: Vec<(String, i64)> = Vec::new();
        let mut seen: HashSet<String> = out.iter().map(|s| s.to_ascii_lowercase()).collect();

        // Check user's custom_allow words first so +(word) additions also autocomplete.
        for w in &self.custom_allow {
            if w.len() > lower.len() && w.starts_with(lower) && seen.insert(w.clone()) {
                let score = self.effective_score(w, 1_200, prev_lower);
                scored.push((w.clone(), score));
            }
        }

        // Check personally learned words next (even if not in static EN/ID dicts!).
        for (w, entry) in &self.learned.words {
            if w.len() > lower.len() && w.starts_with(lower) && entry.count >= 1 && seen.insert(w.clone()) {
                let score = self.effective_score(w, 4_000, prev_lower);
                scored.push((w.clone(), score));
            }
        }

        // O(log N) binary search over sorted EN + ID prefix index.
        let start = self.prefix_index.partition_point(|(w, _)| w.as_str() < lower);
        for (w, rank) in self.prefix_index[start..].iter().take(160) {
            if !w.starts_with(lower) {
                break;
            }
            if w.len() == lower.len() {
                continue;
            }
            if seen.insert(w.clone()) {
                let score = self.effective_score(w, *rank, prev_lower);
                scored.push((w.clone(), score));
            }
        }

        scored.sort_by_key(|&(_, s)| s);
        for (w, _) in scored {
            if out.len() >= limit {
                break;
            }
            out.push(self.display_for(original, &w));
        }
    }

    fn find_typo_candidates(
        &self,
        original: &str,
        lower: &str,
        prev_lower: Option<&str>,
    ) -> (Vec<String>, bool) {
        let edits1 = generate_edits1(lower);
        // (word, base_rank, total_score, qwerty_penalty)
        let mut best: Vec<(String, usize, i64, i64)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        // 1. Fast local EN + ID + extra + custom + learned edit-1 matches weighted by QWERTY distance.
        for cand in &edits1 {
            if let Some((k, r)) = self.lookup_rank(cand.as_str()) {
                let key = k.to_string();
                if seen.insert(key.clone()) {
                    let pen = qwerty_edit_penalty(lower, &key);
                    let s = self.effective_score(&key, r, prev_lower) + pen;
                    best.push((key, r, s, pen));
                }
            }
        }

        // 2. Extended 134k English binary-search fallback ONLY when fast ranked edit-1 found nothing.
        if best.is_empty() && lower.len() >= 5 {
            for cand in &edits1 {
                if let Ok(idx) = self.en_all.binary_search(&cand.as_str()) {
                    let word_ref = self.en_all[idx];
                    if seen.insert(word_ref.to_string()) {
                        let base_r = self.en_rank.get(word_ref).copied().unwrap_or(5_500);
                        let pen = qwerty_edit_penalty(lower, word_ref);
                        let s = self.effective_score(word_ref, base_r, prev_lower) + pen;
                        best.push((word_ref.to_string(), base_r, s, pen));
                        if best.len() >= 6 {
                            break;
                        }
                    }
                }
            }
        }

        let from_edit1 = !best.is_empty();
        // 3. Fast edit-2 (covers messy rapid typing like "terkednadla" -> "terkendala").
        if best.is_empty() && lower.len() >= 5 {
            'outer: for e1 in edits1.iter().take(120) {
                for cand in generate_edits1(e1) {
                    if let Some((k, r)) = self.lookup_rank(cand.as_str()) {
                        let key = k.to_string();
                        if seen.insert(key.clone()) {
                            let pen = qwerty_edit2_penalty(lower, &key);
                            let s = self.effective_score(&key, r, prev_lower) + pen;
                            best.push((key, r, s, pen));
                            if best.len() >= 8 {
                                break 'outer;
                            }
                        }
                    }
                }
            }
        }

        if best.is_empty() {
            return (Vec::new(), false);
        }

        best.sort_by_key(|&(_, _, score, _)| score);
        let top_word = &best[0].0;
        let top_rank = best[0].1;
        let top_score = best[0].2;
        let top_pen = best[0].3;
        // Avoid auto-fixing Indonesian affix words (e.g. "kelindung" vs "pelindung")
        // where only the first letter differs from an Indonesian-only dictionary entry.
        let id_prefix_swap = lower.len() >= 5
            && lower.len() == top_word.len()
            && lower.as_bytes()[0] != top_word.as_bytes()[0]
            && lower[1..] == top_word[1..]
            && self.id_rank.contains_key(top_word.as_str())
            && !self.en_rank.contains_key(top_word.as_str());
        let confident = if from_edit1 && !id_prefix_swap {
            if lower.len() >= 4 {
                match best.get(1) {
                    None => top_rank < 6_500,
                    Some(&(_, second_rank, second_score, _)) => {
                        (top_rank < 2_500 && second_rank > top_rank.saturating_mul(3) + 400)
                            || (top_rank < 2_500 && second_score >= top_score + 1_800)
                    }
                }
            } else if lower.len() == 3 {
                // Confident 3-letter QWERTY slip (e.g. "aoa" -> "apa", o next to p).
                top_pen <= 250
                    && top_rank < 1_000
                    && best
                        .get(1)
                        .is_none_or(|&(_, _, second_score, _)| second_score >= top_score + 1_800)
            } else {
                false
            }
        } else if !from_edit1 && lower.len() >= 7 && !id_prefix_swap {
            // Unambiguous fast-typing edit-2 match on long words (e.g. "terkednadla" -> "terkendala").
            best.len() == 1
                && top_rank < 4_000
                && lower.as_bytes().get(..2) == top_word.as_bytes().get(..2)
        } else {
            false
        };

        let cands = best
            .into_iter()
            .take(3)
            .map(|(k, _, _, _)| self.display_for(original, &k))
            .collect();
        (cands, confident)
    }

    fn lookup_rank(&self, word: &str) -> Option<(&str, usize)> {
        let en = self.en_rank.get_key_value(word);
        let id = self.id_rank.get_key_value(word);
        let extra = self.extra_ranks.get_key_value(word);
        let mut best: Option<(&str, usize)> = match (en, id) {
            (Some((k, &r1)), Some((_, &r2))) => Some((k.as_str(), r1.min(r2))),
            (Some((k, &r)), None) | (None, Some((k, &r))) => Some((k.as_str(), r)),
            (None, None) => None,
        };
        if let Some((ek, &er)) = extra {
            best = match best {
                Some((bk, br)) if br <= er => Some((bk, br)),
                _ => Some((ek.as_str(), er)),
            };
        }
        if best.is_some() {
            return best;
        }
        // Match user's custom_allow words (e.g. added via +(word)) with high priority.
        if let Some(k) = self.custom_allow.get(word) {
            return Some((k.as_str(), 1_200));
        }
        // Also match personally learned words that don't exist in static dictionaries yet!
        if let Some((k, entry)) = self.learned.words.get_key_value(word) {
            if entry.count >= 5 {
                return Some((k.as_str(), 3_500usize.saturating_sub((entry.count as usize) * 150)));
            }
        }
        None
    }
}

fn load_learned() -> LearnedData {
    let Ok(raw) = std::fs::read_to_string(learned_dict_path()) else {
        return LearnedData::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn write_learned_json(json: &str) {
    let path = learned_dict_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, json);
}

fn qwerty_pos(b: u8) -> Option<(f32, f32)> {
    match b {
        b'q' => Some((0.0, 0.0)),
        b'w' => Some((0.0, 1.0)),
        b'e' => Some((0.0, 2.0)),
        b'r' => Some((0.0, 3.0)),
        b't' => Some((0.0, 4.0)),
        b'y' => Some((0.0, 5.0)),
        b'u' => Some((0.0, 6.0)),
        b'i' => Some((0.0, 7.0)),
        b'o' => Some((0.0, 8.0)),
        b'p' => Some((0.0, 9.0)),
        b'a' => Some((1.0, 0.25)),
        b's' => Some((1.0, 1.25)),
        b'd' => Some((1.0, 2.25)),
        b'f' => Some((1.0, 3.25)),
        b'g' => Some((1.0, 4.25)),
        b'h' => Some((1.0, 5.25)),
        b'j' => Some((1.0, 6.25)),
        b'k' => Some((1.0, 7.25)),
        b'l' => Some((1.0, 8.25)),
        b'z' => Some((2.0, 0.75)),
        b'x' => Some((2.0, 1.75)),
        b'c' => Some((2.0, 2.75)),
        b'v' => Some((2.0, 3.75)),
        b'b' => Some((2.0, 4.75)),
        b'n' => Some((2.0, 5.75)),
        b'm' => Some((2.0, 6.75)),
        _ => None,
    }
}

fn qwerty_dist(a: u8, b: u8) -> f32 {
    if a == b {
        return 0.0;
    }
    match (qwerty_pos(a), qwerty_pos(b)) {
        (Some((r1, c1)), Some((r2, c2))) => ((r1 - r2).powi(2) + (c1 - c2).powi(2)).sqrt(),
        _ => 4.0,
    }
}

/// Score edit-1 candidates by physical QWERTY proximity so "aoa" strongly prefers "apa" over "ada".
fn qwerty_edit_penalty(orig: &str, cand: &str) -> i64 {
    let ob = orig.as_bytes();
    let cb = cand.as_bytes();
    if ob.len() == cb.len() {
        let mut diffs = [0usize; 3];
        let mut count = 0usize;
        for i in 0..ob.len() {
            if ob[i] != cb[i] {
                if count < 3 {
                    diffs[count] = i;
                }
                count += 1;
            }
        }
        // Adjacent transposition (e.g. "teh" -> "the", "yagn" -> "yang").
        if count == 2
            && diffs[0] + 1 == diffs[1]
            && ob[diffs[0]] == cb[diffs[1]]
            && ob[diffs[1]] == cb[diffs[0]]
        {
            return 150;
        }
        // Single-character substitution weighted by QWERTY Euclidean distance.
        if count == 1 {
            let d = qwerty_dist(ob[diffs[0]], cb[diffs[0]]);
            return if d <= 1.25 {
                200
            } else if d <= 1.65 {
                750
            } else if d <= 2.60 {
                2_200
            } else {
                5_500
            };
        }
        return 3_000;
    }
    // Extra stray/fat-finger key in original (orig is 1 char longer than cand).
    if ob.len() == cb.len() + 1 {
        let mut i = 0;
        while i < cb.len() && ob[i] == cb[i] {
            i += 1;
        }
        let extra = ob[i];
        let near_prev = i > 0 && qwerty_dist(extra, ob[i - 1]) <= 1.5;
        let near_next = i + 1 < ob.len() && qwerty_dist(extra, ob[i + 1]) <= 1.5;
        return if near_prev || near_next { 220 } else { 550 };
    }
    // Missing key in original (orig is 1 char shorter than cand).
    if ob.len() + 1 == cb.len() {
        return 500;
    }
    2_500
}

fn qwerty_edit2_penalty(orig: &str, cand: &str) -> i64 {
    let mut pen = 2_500;
    if orig.as_bytes().get(..2) == cand.as_bytes().get(..2) {
        pen -= 600;
    }
    pen
}

fn generate_edits1(word: &str) -> Vec<String> {
    let bytes = word.as_bytes();
    let n = bytes.len();
    let mut out = Vec::with_capacity(n * 54 + 26);

    // 1. Deletions (fast-typing stray key)
    for i in 0..n {
        let mut s = String::with_capacity(n - 1);
        s.push_str(&word[..i]);
        s.push_str(&word[i + 1..]);
        out.push(s);
    }
    // 2. Adjacent transpositions (rapid finger swap)
    for i in 0..n.saturating_sub(1) {
        if bytes[i] != bytes[i + 1] {
            let mut b = bytes.to_vec();
            b.swap(i, i + 1);
            out.push(String::from_utf8(b).unwrap());
        }
    }
    // 3a. QWERTY-adjacent substitutions first (prioritizes realistic slips in edit-2 budget)
    for i in 0..n {
        let orig = bytes[i];
        for c in b'a'..=b'z' {
            if c != orig && qwerty_dist(orig, c) <= 1.65 {
                let mut b = bytes.to_vec();
                b[i] = c;
                out.push(String::from_utf8(b).unwrap());
            }
        }
    }
    // 3b. Remaining substitutions
    for i in 0..n {
        let orig = bytes[i];
        for c in b'a'..=b'z' {
            if c != orig && qwerty_dist(orig, c) > 1.65 {
                let mut b = bytes.to_vec();
                b[i] = c;
                out.push(String::from_utf8(b).unwrap());
            }
        }
    }
    // 4. Insertions (skipped key)
    for i in 0..=n {
        for c in b'a'..=b'z' {
            let mut s = String::with_capacity(n + 1);
            s.push_str(&word[..i]);
            s.push(c as char);
            s.push_str(&word[i..]);
            out.push(s);
        }
    }
    out
}

fn apply_case(original: &str, replacement: &str) -> String {
    if replacement.bytes().any(|b| b.is_ascii_uppercase()) {
        return replacement.to_string();
    }
    if original.len() > 1 && original.bytes().all(|b| b.is_ascii_uppercase() || b == b'\'') {
        return replacement.to_ascii_uppercase();
    }
    if original.bytes().next().is_some_and(|b| b.is_ascii_uppercase()) {
        let mut chars = replacement.chars();
        if let Some(first) = chars.next() {
            return format!("{}{}", first.to_ascii_uppercase(), chars.as_str());
        }
    }
    replacement.to_string()
}

/// Lightweight English vowel-sound check (~98% everyday accuracy, 0 extra RAM).
fn starts_with_vowel_sound(lower: &str) -> bool {
    const SILENT_H: &[&str] = &["hour", "honest", "honor", "honour", "heir", "herb"];
    const CONSONANT_SOUND_VOWEL: &[&str] = &[
        "uni", "use", "user", "used", "using", "usual", "useful", "useless", "util", "utensil",
        "euro", "eulogy", "euphem", "once", "one", "ones", "ubiqu", "uran", "urin", "uter",
    ];
    if SILENT_H.iter().any(|p| lower.starts_with(p)) {
        return true;
    }
    if CONSONANT_SOUND_VOWEL.iter().any(|p| lower.starts_with(p)) {
        return false;
    }
    if lower.starts_with("mp") && lower.as_bytes().get(2).is_some_and(|b| b.is_ascii_digit()) {
        return true;
    }
    matches!(lower.as_bytes().first(), Some(b'a' | b'e' | b'i' | b'o' | b'u'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_common_english_typos() {
        let d = Dictionary::load();
        let s = d.suggest("teh", None).expect("should suggest for teh");
        assert_eq!(s.candidates[0], "the");
        assert!(s.confident);

        let s2 = d.suggest("Teh", None).expect("should preserve case");
        assert_eq!(s2.candidates[0], "The");

        let s3 = d.suggest("recieve", None).expect("should suggest receive");
        assert_eq!(s3.candidates[0], "receive");
        assert!(s3.confident);
    }

    #[test]
    fn skips_valid_english_indonesian_and_acronyms() {
        let d = Dictionary::load();
        assert!(d.suggest("hello", None).is_none());
        assert!(d.suggest("tidak", None).is_none());
        assert!(d.suggest("sudah", None).is_none());
        assert!(d.suggest("banget", None).is_none());
        assert!(d.suggest("PDF", None).is_none());
        assert!(d.suggest("KTP", None).is_none());
        assert!(d.suggest("v2", None).is_none());
    }

    #[test]
    fn predicts_three_prefix_candidates_without_autofix() {
        let d = Dictionary::load();
        let s0 = d.suggest("ama", None).expect("prefix suggestions for ama");
        assert!(!s0.confident, "prefix predictions must never auto-fix");
        assert_eq!(s0.candidates.len(), 3);
        assert!(s0.candidates.iter().any(|c| c == "amazing" || c == "aman" || c == "amazon"));

        let s = d.suggest("amaz", None).expect("prefix suggestions for amaz");
        assert!(!s.confident, "prefix predictions must never auto-fix");
        assert!(!s.is_typo);
        assert!(s.candidates.iter().any(|c| c == "amazing"));
        assert!(s.candidates.len() <= 3);

        let s2 = d.suggest("trans", None).expect("prefix suggestions for trans");
        assert_eq!(s2.candidates.len(), 3);
    }

    #[test]
    fn learns_personal_words_and_bigrams() {
        let mut d = Dictionary::load();
        d.learned.words.clear();
        d.learned.bigrams.clear();

        d.learn_word(Some("jakarta"), "Nusantara");
        d.learn_word(Some("jakarta"), "Nusantara");
        d.learn_word(Some("jakarta"), "Nusantara");
        d.learn_word(Some("jakarta"), "Nusantara");
        d.learn_word(Some("jakarta"), "Nusantara");

        // Now "nusan" after "jakarta" should promote Nusantara to #1!
        let s = d
            .suggest("nusan", Some("jakarta"))
            .expect("should predict learned word");
        assert_eq!(s.candidates[0], "Nusantara");

        // Complete learned word should no longer be flagged.
        assert!(d.suggest("Nusantara", None).is_none());

        // Typo of a newly learned word that doesn't exist in static dicts should be fixed!
        let typo = d.suggest("Nusantaa", None).expect("should fix learned word typo");
        assert_eq!(typo.candidates[0], "Nusantara");

        // AI-learned valid word & personal typo rule work offline immediately.
        let mut ai_fixes = HashMap::new();
        ai_fixes.insert("ngketik".into(), "ngetik".into());
        assert!(d.apply_ai_learning(&["Taurify".into()], &ai_fixes));
        assert!(d.is_known_word("Taurify"));
        assert_eq!(d.suggest("ngketik", None).unwrap().candidates[0], "ngetik");
    }

    #[test]
    fn detects_indonesian_and_english_typos() {
        let mut d = Dictionary::load();
        d.learned.words.clear();
        d.learned.fixes.clear();
        assert_eq!(d.suggest("tiadk", None).unwrap().candidates[0], "tidak");
        assert_eq!(d.suggest("menegtik", None).unwrap().candidates[0], "mengetik");
        assert_eq!(d.suggest("helo", None).unwrap().candidates[0], "hello");
        assert_eq!(d.suggest("englsih", None).unwrap().candidates[0], "english");
        assert_eq!(d.suggest("beautful", None).unwrap().candidates[0], "beautiful");
        assert_eq!(d.suggest("suggestoin", None).unwrap().candidates[0], "suggestion");
    }

    #[test]
    fn harper_handles_extended_english_vocabulary() {
        let d = Dictionary::load();
        // Valid words outside small frequency lists should not be flagged.
        assert!(d.is_known_word("punctuation"));
        assert!(d.is_known_word("uninstalling"));
        assert!(d.suggest("punctuation", None).is_none());
        // Longer typos caught by Harper's curated dictionary.
        let s1 = d.suggest("accomodation", None).expect("harper accommodation");
        assert!(s1.candidates.iter().any(|c| c == "accommodation"));
        let s2 = d.suggest("independant", None).expect("harper independent");
        assert!(s2.candidates.iter().any(|c| c == "independent"));
    }

    #[test]
    fn harper_catches_article_and_duplicate_words() {
        let d = Dictionary::load();
        let s1 = d.check_phrase_grammar("a", "email").expect("a email -> an email");
        assert_eq!(s1.candidates[0], "an email");
        assert_eq!(s1.original, "a email");
        assert!(s1.confident);

        let s2 = d.check_phrase_grammar("A", "hour").expect("A hour -> An hour");
        assert_eq!(s2.candidates[0], "An hour");

        let s3 = d.check_phrase_grammar("an", "university").expect("an university -> a university");
        assert_eq!(s3.candidates[0], "a university");

        let s4 = d.check_phrase_grammar("the", "the").expect("the the -> the");
        assert_eq!(s4.candidates[0], "the");

        // Correct pairs & Indonesian words stay untouched.
        assert!(d.check_phrase_grammar("an", "email").is_none());
        assert!(d.check_phrase_grammar("a", "university").is_none());
    }

    #[test]
    fn does_not_autofix_indonesian_prefix_swap() {
        let mut d = Dictionary::load();
        let s = d.suggest("kelindung", None).expect("suggests pelindung");
        assert_eq!(s.candidates[0], "pelindung");
        assert!(s.is_typo);
        assert!(!s.confident, "must not auto-fix kelindung -> pelindung");

        d.custom_allow.insert("kelindung".into());
        assert!(d.suggest("kelindung", None).is_none());
    }

    #[test]
    fn guards_ai_learn_prefixes_and_supports_snippets() {
        let mut d = Dictionary::load();
        d.learned.fixes.clear();
        let mut bad_fixes = HashMap::new();
        bad_fixes.insert("rea".into(), "read".into());
        bad_fixes.insert("sugges".into(), "suggestions".into());
        bad_fixes.insert("typijn".into(), "typing".into());
        d.apply_ai_learning(&[], &bad_fixes);
        assert!(!d.learned.fixes.contains_key("rea"));
        assert!(!d.learned.fixes.contains_key("sugges"));
        assert_eq!(d.learned.fixes.get("typijn").map(String::as_str), Some("typing"));

        d.custom_map.insert(";ty".into(), "Thank you so much!".into());
        let sn = d.suggest(";ty", None).expect("snippet expansion");
        assert_eq!(sn.candidates[0], "Thank you so much!");
        assert!(sn.confident);
        assert!(!sn.is_typo);
    }

    #[test]
    fn ranks_qwerty_neighbors_first_and_fixes_fast_custom_typos() {
        let mut d = Dictionary::load();
        d.learned.words.clear();
        d.learned.fixes.clear();
        // On QWERTY, 'o' is next to 'p' (dist 1.0) vs far from 'd' (dist 5.8) -> "apa" beats "ada"!
        let s = d.suggest("aoa", None).expect("suggests for aoa");
        assert_eq!(s.candidates[0], "apa", "expected apa #1 for aoa, got {:?}", s.candidates);
        assert!(s.confident);

        // Fast messy 2-edit typo on a custom word added via +(word)
        d.custom_allow.insert("terkendala".into());
        let s2 = d.suggest("terkednadla", None).expect("fixes terkednadla");
        assert_eq!(s2.candidates[0], "terkendala");
        assert!(s2.confident);

        // Prefix autocomplete also includes custom_allow words
        let s3 = d.suggest("terken", None).expect("predicts terkendala");
        assert!(s3.candidates.iter().any(|c| c == "terkendala"));
    }

    #[test]
    fn merges_early_space_split_words_without_false_positives() {
        let mut d = Dictionary::load();
        d.custom_allow.insert("terkendala".into());

        let m1 = d.check_phrase_grammar("wit", "h").expect("wit h -> with");
        assert_eq!(m1.candidates[0], "with");
        assert_eq!(m1.original, "wit h");
        assert!(m1.confident);

        assert_eq!(d.check_phrase_grammar("tha", "t").unwrap().candidates[0], "that");
        assert_eq!(d.check_phrase_grammar("th", "at").unwrap().candidates[0], "that");
        assert_eq!(d.check_phrase_grammar("wi", "th").unwrap().candidates[0], "with");
        assert_eq!(d.check_phrase_grammar("tida", "k").unwrap().candidates[0], "tidak");
        assert_eq!(d.check_phrase_grammar("terkend", "ala").unwrap().candidates[0], "terkendala");
        assert_eq!(d.check_phrase_grammar("terkendal", "a").unwrap().candidates[0], "terkendala");

        // Normal two-word phrases must never be merged.
        assert!(d.check_phrase_grammar("have", "a").is_none());
        assert!(d.check_phrase_grammar("did", "i").is_none());
        assert!(d.check_phrase_grammar("with", "that").is_none());
        assert!(d.check_phrase_grammar("in", "the").is_none());
    }

    #[test]
    fn custom_entry_parse_upsert_and_remove() {
        let initial = "# Header\nTauri\n;ty=Thank you!\ngh=GitHub\n";
        let list = parse_custom_entries(initial);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].key, "gh");
        assert_eq!(list[0].kind, "fix");
        assert_eq!(list[1].key, ";ty");
        assert_eq!(list[1].kind, "snippet");
        assert_eq!(list[2].key, "Tauri");
        assert_eq!(list[2].kind, "word");

        let added = upsert_custom_text(initial, ";greet", "Hello there, how are you?");
        assert!(added.contains(";greet=Hello there, how are you?\n"));

        let replaced = upsert_custom_text(&added, ";TY", "Thanks a lot!");
        let after_replace = parse_custom_entries(&replaced);
        let ty_hits: Vec<_> = after_replace
            .iter()
            .filter(|e| e.key.eq_ignore_ascii_case(";ty"))
            .collect();
        assert_eq!(ty_hits.len(), 1);
        assert_eq!(ty_hits[0].value, "Thanks a lot!");

        let removed = remove_custom_text(&replaced, "TAURI");
        assert!(removed.starts_with("# Header\n"));
        assert!(!removed.to_ascii_lowercase().contains("tauri"));
    }

    #[test]
    fn smartphone_suggest_bar_always_shows_for_words() {
        let mut d = Dictionary::load();
        d.learned.words.clear();
        d.learned.fixes.clear();

        // Valid common word still shows pill (confident=false so Space never alters it).
        let ok = d.suggest_bar("hello", None).expect("bar shows for valid word");
        assert!(!ok.confident);
        assert!(!ok.is_typo);
        assert_eq!(ok.candidates[0], "hello");

        // Unknown long word shows pill with +word chip (is_typo=true) and confident=false.
        let unk = d.suggest_bar("Xzqwerty", None).expect("bar shows for unknown word");
        assert!(!unk.confident);
        assert!(unk.is_typo);
        assert_eq!(unk.candidates[0], "Xzqwerty");

        // Existing auto-fix behavior in `suggest()` stays untouched (returns None for "hello").
        assert!(d.suggest("hello", None).is_none());
    }
}
