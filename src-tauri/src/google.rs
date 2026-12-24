//! Google Translate through the free public endpoint used by browser extensions
//! (no key). Output is shaped like the Claude prompts so the popup renders both.

use serde_json::Value;

/// Same free endpoint on two Google hosts; Google limits each separately.
const HOSTS: [&str; 2] = ["https://translate.googleapis.com", "https://translate.google.com"];
/// A third free endpoint (the one Chrome's dictionary extension uses), plain translation only.
const SIMPLE: &str = "https://clients5.google.com/translate_a/t?client=dict-chrome-ex&sl=auto&tl=vi";
/// Wait before each retry round when Google says "too many requests".
const BACKOFF_MS: [u64; 3] = [0, 900, 2200];

pub const LIMITED: &str = "Google Dịch đang tạm giới hạn vì dịch nhiều trong thời gian ngắn. Đợi vài giây rồi bấm Thử lại.";

enum Fail {
    /// 429 / 503 / "sorry" page: worth retrying a bit later or on another host.
    Limited,
    /// No network or another error: retrying will not help.
    Other(String),
}

async fn fetch(url: String) -> Result<Value, Fail> {
    let resp = crate::http()
        .get(url)
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36")
        .send()
        .await
        .map_err(|_| Fail::Other("Không kết nối được Google Dịch, kiểm tra mạng".into()))?;
    let code = resp.status().as_u16();
    if code == 429 || code == 503 || code == 302 {
        return Err(Fail::Limited);
    }
    if !resp.status().is_success() {
        return Err(Fail::Other(format!("Google Dịch trả lỗi {code}")));
    }
    // A redirect to the "unusual traffic" page comes back as HTML, not JSON.
    resp.json::<Value>().await.map_err(|_| Fail::Limited)
}

fn single_url(host: &str, text: &str, extra: &str) -> String {
    format!(
        "{host}/translate_a/single?client=gtx&sl=auto&tl=vi&hl=vi&dj=1&dt=t{extra}&q={}",
        urlencoding::encode(text)
    )
}

/// Full response (with dictionary parts when `extra` asks), retried across hosts.
async fn call(text: &str, extra: &str) -> Result<Value, String> {
    for wait in BACKOFF_MS {
        if wait > 0 {
            tokio_sleep(wait).await;
        }
        for host in HOSTS {
            match fetch(single_url(host, text, extra)).await {
                Ok(v) => return Ok(v),
                Err(Fail::Other(e)) => return Err(e),
                Err(Fail::Limited) => {}
            }
        }
    }
    Err(LIMITED.into())
}

/// First string anywhere in a JSON value (the simple endpoint nests its answer).
fn first_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Array(a) => a.iter().find_map(first_string),
        _ => None,
    }
}

/// Plain translation: the main endpoint on both hosts, then the simple one, retried.
async fn plain(text: &str) -> Result<String, String> {
    for wait in BACKOFF_MS {
        if wait > 0 {
            tokio_sleep(wait).await;
        }
        for host in HOSTS {
            match fetch(single_url(host, text, "")).await {
                Ok(v) => {
                    let t = joined(&v);
                    if !t.is_empty() {
                        return Ok(t);
                    }
                }
                Err(Fail::Other(e)) => return Err(e),
                Err(Fail::Limited) => {}
            }
        }
        let url = format!("{SIMPLE}&q={}", urlencoding::encode(text));
        if let Ok(v) = fetch(url).await {
            if let Some(t) = first_string(&v).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
                return Ok(t);
            }
        }
    }
    Err(LIMITED.into())
}

async fn tokio_sleep(ms: u64) {
    tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
}

fn joined(v: &Value) -> String {
    v["sentences"]
        .as_array()
        .map(|a| a.iter().filter_map(|s| s["trans"].as_str()).collect::<String>())
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn pos_vi(pos: &str) -> String {
    match pos.to_lowercase().as_str() {
        "noun" | "danh từ" => "danh từ",
        "verb" | "động từ" => "động từ",
        "adjective" | "tính từ" => "tính từ",
        "adverb" | "trạng từ" | "phó từ" => "trạng từ",
        "preposition" | "giới từ" => "giới từ",
        "pronoun" | "đại từ" => "đại từ",
        "conjunction" | "liên từ" => "liên từ",
        "interjection" | "thán từ" => "thán từ",
        "abbreviation" | "viết tắt" => "viết tắt",
        "phrase" | "cụm từ" => "cụm từ",
        "prefix" => "tiền tố",
        "suffix" => "hậu tố",
        "article" => "mạo từ",
        other => return other.to_string(),
    }
    .to_string()
}

/// One line: "| nghĩa" (Google has no IPA).
pub async fn short(text: &str) -> Result<String, String> {
    let t = plain(text).await?;
    Ok(format!("| {t}"))
}

/// Dictionary lines: "# loại từ" / "- nghĩa" / "EN: ví dụ".
pub async fn detail(text: &str) -> Result<String, String> {
    let v = call(text, "&dt=bd&dt=ex").await?;
    let mut out = String::new();
    if let Some(dict) = v["dict"].as_array() {
        for d in dict.iter().take(3) {
            let pos = d["pos"].as_str().unwrap_or("");
            let words: Vec<&str> = d["entry"]
                .as_array()
                .map(|e| e.iter().filter_map(|x| x["word"].as_str()).take(4).collect())
                .unwrap_or_default();
            if words.is_empty() {
                continue;
            }
            out.push_str(&format!("# {}\n", pos_vi(if pos.is_empty() { "nghĩa" } else { pos })));
            for w in words {
                out.push_str(&format!("- {w}\n"));
            }
        }
    }
    if out.is_empty() {
        let t = joined(&v);
        if t.is_empty() {
            return Err("Google Dịch không có thêm nghĩa cho từ này".into());
        }
        out.push_str(&format!("# nghĩa\n- {t}\n"));
    }
    if let Some(ex) = v["examples"]["example"].as_array().and_then(|a| a.first()) {
        if let Some(t) = ex["text"].as_str() {
            let clean = t.replace("<b>", "").replace("</b>", "");
            out.push_str(&format!("EN: {clean}\n"));
        }
    }
    Ok(out)
}

/// Plain translation of a sentence / paragraph.
pub async fn sentence(text: &str) -> Result<String, String> {
    // Keep each request a sane size; Google rejects very long query strings.
    let mut out = String::new();
    let mut chunk = String::new();
    for para in text.split('\n') {
        if chunk.len() + para.len() > 1500 && !chunk.is_empty() {
            out.push_str(&plain(&chunk).await?);
            out.push('\n');
            chunk.clear();
        }
        if !chunk.is_empty() {
            chunk.push('\n');
        }
        chunk.push_str(para);
    }
    if !chunk.is_empty() {
        out.push_str(&plain(&chunk).await?);
    }
    let out = out.trim().to_string();
    if out.is_empty() {
        return Err("Google Dịch không trả kết quả".into());
    }
    Ok(out)
}
