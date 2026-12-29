use std::io::Read;
use std::time::Duration;
use ws_types::{HashLookupResult, HashLookupVerdict};

const EICAR_SHA256: &str = "275a021bbfb6489e54d471899f7db9d1663fc695ec2fe2a2c4538aabf651fd0f";
const MAX_RESPONSE_BYTES: u64 = 2 * 1024 * 1024;

pub fn validate_sha256(hash: &str) -> Result<String, String> {
    let clean = hash.trim().to_lowercase();
    if clean.len() != 64 || !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid SHA-256 hash: expected 64 hexadecimal characters.".to_string());
    }
    Ok(clean)
}

pub fn validate_vt_api_key(key: &str) -> Result<String, String> {
    let clean = key.trim();
    if clean.len() < 16
        || clean.len() > 128
        || !clean
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err("Invalid VirusTotal API key format.".to_string());
    }
    Ok(clean.to_string())
}

fn read_bounded_json(resp: ureq::Response, provider: &str) -> Result<serde_json::Value, String> {
    serde_json::from_reader(resp.into_reader().take(MAX_RESPONSE_BYTES))
        .map_err(|_| format!("Failed to parse {provider} response."))
}

fn map_http_error(provider: &str, err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(401 | 403, _) => {
            format!("{provider} rejected the API key or denied access.")
        }
        ureq::Error::Status(429, _) => {
            format!("{provider} rate limit exceeded. Please try again later.")
        }
        ureq::Error::Status(code, _) => {
            format!("{provider} returned HTTP status {code}.")
        }
        ureq::Error::Transport(_) => {
            format!("Network error while contacting {provider}.")
        }
    }
}

pub fn lookup_sha256(hash: &str, vt_api_key: Option<&str>) -> Result<HashLookupResult, String> {
    let sha = validate_sha256(hash)?;

    // Instant recognition for standard harmless EICAR test signature
    if sha == EICAR_SHA256 {
        return Ok(HashLookupResult {
            sha256: sha,
            provider: "Local Test DB".to_string(),
            verdict: HashLookupVerdict::Malicious,
            positives: 1,
            total_engines: 1,
            detail: "EICAR standard antivirus test file signature.".to_string(),
            reference_url: Some("https://www.eicar.org/download-anti-malware-testfile/".to_string()),
        });
    }

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(8))
        .https_only(true)
        .redirects(0)
        .build();

    if let Some(raw_key) = vt_api_key.map(str::trim).filter(|k| !k.is_empty()) {
        let key = validate_vt_api_key(raw_key)?;
        let url = format!("https://www.virustotal.com/api/v3/files/{sha}");
        match agent.get(&url).set("x-apikey", &key).call() {
            Ok(resp) => {
                let json = read_bounded_json(resp, "VirusTotal")?;
                let stats = &json["data"]["attributes"]["last_analysis_stats"];
                let malicious = u32::try_from(stats["malicious"].as_u64().unwrap_or(0)).unwrap_or(u32::MAX);
                let suspicious = u32::try_from(stats["suspicious"].as_u64().unwrap_or(0)).unwrap_or(u32::MAX);
                let harmless = u32::try_from(stats["harmless"].as_u64().unwrap_or(0)).unwrap_or(u32::MAX);
                let undetected = u32::try_from(stats["undetected"].as_u64().unwrap_or(0)).unwrap_or(u32::MAX);
                let total = malicious
                    .saturating_add(suspicious)
                    .saturating_add(harmless)
                    .saturating_add(undetected);
                let positives = malicious.saturating_add(suspicious);

                let verdict = if malicious > 0 {
                    HashLookupVerdict::Malicious
                } else if suspicious > 0 {
                    HashLookupVerdict::Suspicious
                } else if total > 0 {
                    HashLookupVerdict::Clean
                } else {
                    HashLookupVerdict::Unknown
                };

                return Ok(HashLookupResult {
                    sha256: sha.clone(),
                    provider: "VirusTotal v3".to_string(),
                    verdict,
                    positives,
                    total_engines: total,
                    detail: format!("{malicious} malicious, {suspicious} suspicious out of {total} engines."),
                    reference_url: Some(format!("https://www.virustotal.com/gui/file/{sha}")),
                });
            }
            Err(ureq::Error::Status(404, _)) => {
                return Ok(HashLookupResult {
                    sha256: sha,
                    provider: "VirusTotal v3".to_string(),
                    verdict: HashLookupVerdict::Unknown,
                    positives: 0,
                    total_engines: 0,
                    detail: "Hash has not been seen on VirusTotal.".to_string(),
                    reference_url: None,
                });
            }
            Err(e) => return Err(map_http_error("VirusTotal", e)),
        }
    }

    // Fallback: public MalwareBazaar hash-only lookup (no file upload, no API key required)
    match agent
        .post("https://mb-api.abuse.ch/api/v1/")
        .send_form(&[("query", "get_info"), ("hash", &sha)])
    {
        Ok(resp) => {
            let json = read_bounded_json(resp, "MalwareBazaar")?;
            let status = json["query_status"].as_str().unwrap_or("");
            if status == "ok" {
                let sig = json["data"][0]["signature"]
                    .as_str()
                    .unwrap_or("Known malware sample");
                return Ok(HashLookupResult {
                    sha256: sha.clone(),
                    provider: "MalwareBazaar".to_string(),
                    verdict: HashLookupVerdict::Malicious,
                    positives: 1,
                    total_engines: 1,
                    detail: format!("Matched MalwareBazaar sample: {sig}"),
                    reference_url: Some(format!("https://bazaar.abuse.ch/sample/{sha}/")),
                });
            }
            Ok(HashLookupResult {
                sha256: sha,
                provider: "MalwareBazaar".to_string(),
                verdict: HashLookupVerdict::Unknown,
                positives: 0,
                total_engines: 0,
                detail: "Not listed in MalwareBazaar public database.".to_string(),
                reference_url: None,
            })
        }
        Err(e) => Err(map_http_error("MalwareBazaar", e)),
    }
}
