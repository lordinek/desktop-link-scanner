use crate::config::{Config, data_dir};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Ok,
    Warn,
    Bad,
    Unk,
    Err,
    Wait,
}

#[derive(Clone, Debug)]
pub struct Verdict {
    pub level: Level,
    pub text: String,
    pub detail: String,
}

impl Verdict {
    pub fn new(level: Level, text: &str, detail: &str) -> Verdict {
        Verdict { level, text: text.into(), detail: detail.into() }
    }
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

const CACHE_TTL: f64 = 24.0 * 3600.0;

pub struct Client {
    calls: Mutex<Vec<f64>>,
    cache: Mutex<Value>,
    agent: ureq::Agent,
}

pub fn norm(url: &str) -> String {
    let u = url.trim();
    if u.len() >= 4 && u[..4].eq_ignore_ascii_case("www.") { format!("http://{u}") } else { u.to_string() }
}

pub fn looks_like_url(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() || t.chars().any(|c| c.is_whitespace()) {
        return false;
    }
    let l = t.to_ascii_lowercase();
    (l.starts_with("http://") || l.starts_with("https://") || l.starts_with("www.")) && t.len() > 8
}

fn judge(s: &Value, threshold: u64) -> Verdict {
    let g = |k: &str| s.get(k).and_then(|v| v.as_u64()).unwrap_or(0);
    let (mal, sus) = (g("malicious"), g("suspicious"));
    let total: u64 = s.as_object().map(|o| o.values().filter_map(|v| v.as_u64()).sum()).unwrap_or(0).max(1);
    let detail = format!("{mal} malicious, {sus} suspicious / {total} engines");
    if mal >= threshold {
        Verdict::new(Level::Bad, "DANGEROUS", &detail)
    } else if mal > 0 || sus > 0 {
        Verdict::new(Level::Warn, "Suspicious", &detail)
    } else {
        Verdict::new(Level::Ok, "Safe", &detail)
    }
}

impl Client {
    pub fn new() -> Client {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
            .timeout_global(Some(std::time::Duration::from_secs(15)))
            .build()
            .into();
        let cache = std::fs::read_to_string(data_dir().join("cache.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| json!({}));
        Client { calls: Mutex::new(vec![]), cache: Mutex::new(cache), agent }
    }

    fn slot(&self) -> bool {
        let mut c = self.calls.lock().unwrap();
        let n = now();
        c.retain(|t| n - t < 60.0);
        if c.len() >= 4 {
            return false;
        }
        c.push(n);
        true
    }

    pub fn check(&self, cfg: &Config, url: &str) -> Verdict {
        let url = norm(url);
        if cfg.api_key.is_empty() {
            return Verdict::new(Level::Err, "No API key", "Open Desktop Link Scanner and paste your VirusTotal key");
        }
        if let Some(hit) = self.cache.lock().unwrap().get(&url) {
            if now() - hit["t"].as_f64().unwrap_or(0.0) < CACHE_TTL {
                return judge(&hit["stats"], cfg.threshold);
            }
        }
        if !self.slot() {
            return Verdict::new(Level::Err, "Rate limit reached", "Free keys allow 4 checks per minute. Wait a bit.");
        }
        let id = URL_SAFE_NO_PAD.encode(url.as_bytes());
        let resp = self.agent.get(&format!("https://www.virustotal.com/api/v3/urls/{id}")).header("x-apikey", &cfg.api_key).call();
        let mut resp = match resp {
            Ok(r) => r,
            Err(e) => {
                let m: String = e.to_string().chars().take(60).collect();
                return Verdict::new(Level::Err, "Connection error", &m);
            }
        };
        let code = resp.status().as_u16();
        match code {
            200 => {}
            404 => return Verdict::new(Level::Unk, "Never seen by VirusTotal", "No verdict yet. Be careful."),
            429 => return Verdict::new(Level::Err, "Rate limit reached", "VirusTotal says too many requests"),
            401 | 403 => return Verdict::new(Level::Err, &format!("VirusTotal error {code}"), "Check that your API key is correct"),
            _ => return Verdict::new(Level::Err, &format!("VirusTotal error {code}"), ""),
        }
        let body: Value = match resp.body_mut().read_to_string().ok().and_then(|t| serde_json::from_str(&t).ok()) {
            Some(v) => v,
            None => return Verdict::new(Level::Err, "Connection error", "bad response"),
        };
        let stats = body["data"]["attributes"]["last_analysis_stats"].clone();
        if stats.is_null() {
            return Verdict::new(Level::Err, "VirusTotal error", "unexpected response");
        }
        {
            let mut c = self.cache.lock().unwrap();
            c[&url] = json!({"t": now(), "stats": stats});
            let _ = std::fs::write(data_dir().join("cache.json"), serde_json::to_string(&*c).unwrap_or_default());
        }
        judge(&stats, cfg.threshold)
    }
}
