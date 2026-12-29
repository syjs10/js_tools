use serde::Serialize;
use std::{
    io::Write,
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

const LANGUAGES: &[&str] = &[
    "zh-CN", "zh-TW", "en", "ja", "ko", "fr", "de", "es", "ru", "pt", "it",
];
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationResult {
    text: String,
    detected_language: Option<String>,
    target_language: String,
}
fn validate(text: &str, source: &str, target: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("请先输入要翻译的内容。".into());
    }
    if text.chars().count() > 5000 {
        return Err("每次最多翻译 5000 个字符，请缩短内容。".into());
    }
    if (source != "auto" && !LANGUAGES.contains(&source)) || !LANGUAGES.contains(&target) {
        return Err("翻译语言选项无效。".into());
    }
    Ok(())
}
fn parse(value: serde_json::Value, target: String) -> Result<TranslationResult, String> {
    if let Some(rows) = value.as_array() {
        if rows
            .first()
            .and_then(|row| row.get(0))
            .is_some_and(|text| text.is_string())
        {
            let text = rows
                .iter()
                .filter_map(|row| row.get(0)?.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            if !text.trim().is_empty() {
                return Ok(TranslationResult {
                    text,
                    detected_language: rows
                        .first()
                        .and_then(|row| row.get(1))
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned),
                    target_language: target,
                });
            }
        }
        if rows.first().is_some_and(|row| row.is_string()) {
            let text = rows
                .iter()
                .filter_map(serde_json::Value::as_str)
                .collect::<Vec<_>>()
                .join("\n");
            if !text.trim().is_empty() {
                return Ok(TranslationResult {
                    text,
                    detected_language: None,
                    target_language: target,
                });
            }
        }
    }
    let segments = value
        .get(0)
        .and_then(serde_json::Value::as_array)
        .ok_or("翻译服务返回了无法识别的结果，请重试。")?;
    let text = segments
        .iter()
        .filter_map(|segment| segment.get(0).and_then(serde_json::Value::as_str))
        .collect::<String>();
    if text.trim().is_empty() {
        return Err("翻译服务没有返回译文，请重试。".into());
    }
    Ok(TranslationResult {
        text,
        detected_language: value
            .get(2)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        target_language: target,
    })
}
struct TranslationCache {
    values: Vec<(String, String, String, TranslationResult, Instant)>,
    cooldown: Option<Instant>,
    last_request: Option<Instant>,
}
static CACHE: Mutex<TranslationCache> = Mutex::new(TranslationCache {
    values: Vec::new(),
    cooldown: None,
    last_request: None,
});
fn parse_batch(body: &[u8], target: &str) -> Result<TranslationResult, String> {
    // The page RPC has an XSSI prefix and may include length-prefixed JSON frames.
    for line in body.split(|byte| *byte == b'\n') {
        let Ok(serde_json::Value::Array(rows)) = serde_json::from_slice(line) else {
            continue;
        };
        for row in rows {
            if row.get(1).and_then(serde_json::Value::as_str) != Some("MkEWBc") {
                continue;
            }
            let Some(payload) = row.get(2).and_then(serde_json::Value::as_str) else {
                continue;
            };
            let value: serde_json::Value =
                serde_json::from_str(payload).map_err(|_| "翻译服务返回了无法识别的结果。")?;
            let segments = value
                .pointer("/1/0/0/5")
                .and_then(serde_json::Value::as_array)
                .ok_or("翻译服务没有返回译文，请重试。")?;
            let text = segments
                .iter()
                .filter_map(|segment| segment.get(0)?.as_str())
                .collect::<String>();
            if text.trim().is_empty() {
                return Err("翻译服务没有返回译文，请重试。".into());
            }
            return Ok(TranslationResult {
                text,
                detected_language: value
                    .get(2)
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned),
                target_language: target.into(),
            });
        }
    }
    Err("翻译服务返回了无法识别的结果。".into())
}
fn request(
    text: &str,
    source: &str,
    target: &str,
    batch: bool,
) -> Result<TranslationResult, (u16, String)> {
    let mut command = Command::new("curl");
    #[cfg(target_os = "windows")]
    crate::windows_support::no_console(&mut command);
    command.args([
        "--silent",
        "--show-error",
        "--connect-timeout",
        "8",
        "--max-time",
        "20",
        "--write-out",
        "\n%{http_code}",
    ]);
    let payload;
    if batch {
        let arguments = serde_json::json!([[text, source, target, true], [null]]).to_string();
        payload = serde_json::json!([[["MkEWBc", arguments, null, "generic"]]]).to_string();
        command.args([
            "--header",
            "Referer: https://translate.google.com/",
            "--data-urlencode",
            "f.req@-",
            "https://translate.google.com/_/TranslateWebserverUi/data/batchexecute",
        ]);
    } else {
        payload = text.to_owned();
        command.args([
            "--get",
            "--data-urlencode",
            "client=dict-chrome-ex",
            "--data-urlencode",
            "dt=t",
            "--data-urlencode",
            &format!("sl={source}"),
            "--data-urlencode",
            &format!("tl={target}"),
            "--data-urlencode",
            "q@-",
            "https://translate.googleapis.com/translate_a/t",
        ]);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| (0, "无法启动系统网络请求。".into()))?;
    if child
        .stdin
        .take()
        .ok_or((0, "无法发送翻译请求。".into()))?
        .write_all(payload.as_bytes())
        .is_err()
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err((0, "发送翻译请求失败。".into()));
    }
    let output = child
        .wait_with_output()
        .map_err(|_| (0, "翻译请求失败。".into()))?;
    if !output.status.success() {
        return Err((
            0,
            match output.status.code().unwrap_or(0) {
                5 | 6 => "无法解析翻译服务地址，请检查 DNS 或代理。",
                7 => "无法连接翻译服务，请检查网络或代理。",
                28 => "翻译请求超时，请稍后重试。",
                35 | 60 => "翻译服务 TLS 连接失败，请检查系统时间、证书或代理。",
                _ => "翻译网络请求失败，请稍后重试。",
            }
            .into(),
        ));
    }
    let split = output
        .stdout
        .iter()
        .rposition(|byte| *byte == b'\n')
        .ok_or((0, "翻译服务响应格式无效。".into()))?;
    let status = std::str::from_utf8(&output.stdout[split + 1..])
        .ok()
        .and_then(|code| code.trim().parse::<u16>().ok())
        .unwrap_or(0);
    if status != 200 {
        return Err((
            status,
            match status {
                429 => "翻译服务请求过于频繁（HTTP 429），已暂停自动请求，请一分钟后重试。".into(),
                403 => "翻译服务拒绝请求（HTTP 403），请稍后重试或更换网络。".into(),
                _ => format!("翻译服务暂不可用（HTTP {status}），请稍后重试。"),
            },
        ));
    }
    if batch {
        return parse_batch(&output.stdout[..split], target).map_err(|error| (200, error));
    }
    let value = serde_json::from_slice(&output.stdout[..split])
        .map_err(|_| (200, "翻译服务返回了无法识别的结果。".into()))?;
    parse(value, target.into()).map_err(|error| (200, error))
}
fn translate(text: String, source: String, target: String) -> Result<TranslationResult, String> {
    let mut cache = CACHE.lock().map_err(|_| "翻译状态暂不可用。")?;
    translate_cached(&mut cache, text, source, target, request)
}
fn translate_cached(
    cache: &mut TranslationCache,
    text: String,
    source: String,
    target: String,
    mut fetch: impl FnMut(&str, &str, &str, bool) -> Result<TranslationResult, (u16, String)>,
) -> Result<TranslationResult, String> {
    if let Some((_, _, _, result, _)) = cache.values.iter().find(|(input, from, to, _, time)| {
        input == &text
            && from == &source
            && to == &target
            && time.elapsed() < Duration::from_secs(300)
    }) {
        return Ok(result.clone());
    }
    if cache
        .cooldown
        .is_some_and(|time| time.elapsed() < Duration::from_secs(60))
    {
        return Err("翻译服务请求过于频繁（HTTP 429），请一分钟后重试。".into());
    }
    if cache
        .last_request
        .is_some_and(|time| time.elapsed() < Duration::from_millis(700))
    {
        return Err("翻译请求间隔太短，请稍后重试。".into());
    }
    let result = fetch(&text, &source, &target, true).or_else(|failure| {
        if failure.0 == 429 {
            Err(failure)
        } else {
            fetch(&text, &source, &target, false)
        }
    });
    cache.last_request = Some(Instant::now());
    match result {
        Ok(result) => {
            cache.cooldown = None;
            if cache.values.len() >= 40 {
                cache.values.remove(0);
            }
            cache
                .values
                .push((text, source, target, result.clone(), Instant::now()));
            Ok(result)
        }
        Err((status, error)) => {
            if status == 429 {
                cache.cooldown = Some(Instant::now());
            }
            Err(error)
        }
    }
}
#[tauri::command]
pub async fn translate_text(
    text: String,
    source: String,
    target: String,
) -> Result<TranslationResult, String> {
    validate(&text, &source, &target)?;
    tauri::async_runtime::spawn_blocking(move || translate(text, source, target))
        .await
        .map_err(|_| "翻译任务失败，请重试。".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requests_fallback_cache_and_stop_on_rate_limit() {
        let mut cache = TranslationCache {
            values: Vec::new(),
            cooldown: None,
            last_request: None,
        };
        let mut attempts = Vec::new();
        let translated = translate_cached(
            &mut cache,
            "hello".into(),
            "auto".into(),
            "zh-CN".into(),
            |_, _, target, page| {
                attempts.push(page);
                if page {
                    Err((503, "unavailable".into()))
                } else {
                    Ok(TranslationResult {
                        text: "你好".into(),
                        detected_language: Some("en".into()),
                        target_language: target.into(),
                    })
                }
            },
        )
        .unwrap();
        assert_eq!(translated.text, "你好");
        assert_eq!(attempts, [true, false]);
        assert_eq!(
            translate_cached(
                &mut cache,
                "hello".into(),
                "auto".into(),
                "zh-CN".into(),
                |_, _, _, _| panic!("cache must avoid network")
            )
            .unwrap()
            .text,
            "你好"
        );
        assert!(translate_cached(
            &mut cache,
            "world".into(),
            "auto".into(),
            "zh-CN".into(),
            |_, _, _, _| panic!("minimum interval must avoid network")
        )
        .is_err());
        cache.last_request = None;
        let mut calls = 0;
        assert!(translate_cached(
            &mut cache,
            "world".into(),
            "auto".into(),
            "zh-CN".into(),
            |_, _, _, _| {
                calls += 1;
                Err((429, "rate limited".into()))
            }
        )
        .is_err());
        assert_eq!(calls, 1);
        assert!(translate_cached(
            &mut cache,
            "new".into(),
            "auto".into(),
            "zh-CN".into(),
            |_, _, _, _| panic!("cooldown must avoid network")
        )
        .is_err());
    }
    #[test]
    fn page_rpc_preserves_newlines_and_detected_language() {
        let payload = serde_json::json!([
            null,
            [[[null, null, null, null, null, [["你好"], ["\n世界"]]]]],
            "en"
        ]);
        let frame =
            serde_json::json!([["wrb.fr", "MkEWBc", payload.to_string()], ["di", 33]]).to_string();
        let body = format!(")]}}'\n\n{}\n{frame}", frame.len());
        let result = parse_batch(body.as_bytes(), "zh-CN").unwrap();
        assert_eq!(result.text, "你好\n世界");
        assert_eq!(result.detected_language.as_deref(), Some("en"));
        assert!(parse_batch(b"429 Too Many Requests", "en").is_err());
    }
    #[test]
    fn compact_responses_preserve_segments_and_language() {
        let result = parse(
            serde_json::json!([["你好", "en"], ["世界", "en"]]),
            "zh-CN".into(),
        )
        .unwrap();
        assert_eq!(result.text, "你好\n世界");
        assert_eq!(result.detected_language.as_deref(), Some("en"));
        assert!(parse(serde_json::json!([]), "en".into()).is_err());
    }
    #[test]
    #[ignore = "Sends only hello to the configured Google service"]
    fn native_translation_hello() {
        let result = translate("hello".into(), "auto".into(), "zh-CN".into()).unwrap();
        assert!(!result.text.is_empty());
        println!("hello → {}", result.text);
    }
    #[test]
    fn validates_limits_unicode_and_language_codes() {
        assert!(validate("Hello", "auto", "zh-CN").is_ok());
        assert!(validate(&"🚀".repeat(5000), "en", "zh-CN").is_ok());
        assert!(validate(&"🚀".repeat(5001), "en", "zh-CN").is_err());
        for (text, source, target) in [
            (" ", "auto", "en"),
            ("Hello", "invalid", "en"),
            ("Hello", "en", "auto"),
        ] {
            assert!(validate(text, source, target).is_err());
        }
    }
    #[test]
    fn combines_translated_segments_and_keeps_detected_language() {
        let value = serde_json::json!([[["你好", "Hello"], ["\n世界", "world"]], null, "en"]);
        let result = parse(value, "zh-CN".into()).unwrap();
        assert_eq!(result.text, "你好\n世界");
        assert_eq!(result.detected_language.as_deref(), Some("en"));
        assert_eq!(result.target_language, "zh-CN");
        for value in [
            serde_json::json!({"error":"unavailable"}),
            serde_json::json!([[], null, "en"]),
        ] {
            assert!(parse(value, "zh-CN".into()).is_err());
        }
    }
}
