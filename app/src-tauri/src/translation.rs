use serde::Serialize;
use std::{
    io::Write,
    process::{Command, Stdio},
};

const LANGUAGES: &[&str] = &[
    "zh-CN", "zh-TW", "en", "ja", "ko", "fr", "de", "es", "ru", "pt", "it",
];
#[derive(Serialize)]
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
#[tauri::command]
pub async fn translate_text(
    text: String,
    source: String,
    target: String,
) -> Result<TranslationResult, String> {
    validate(&text, &source, &target)?;
    tauri::async_runtime::spawn_blocking(move || {
        // Keep original text off command arguments and out of logs. The fixed service uses HTTPS verification.
        let mut command = Command::new("curl");
        #[cfg(target_os = "windows")]
        crate::windows_support::no_console(&mut command);
        let mut child = command
            .args([
                "--fail",
                "--silent",
                "--show-error",
                "--connect-timeout",
                "8",
                "--max-time",
                "20",
                "--get",
                "--data-urlencode",
                "client=gtx",
                "--data-urlencode",
                "dt=t",
                "--data-urlencode",
                &format!("sl={source}"),
                "--data-urlencode",
                &format!("tl={target}"),
                "--data-urlencode",
                "q@-",
                "https://translate.googleapis.com/translate_a/single",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| "无法启动网络请求，请检查系统是否提供 curl。")?;
        let written = child
            .stdin
            .take()
            .ok_or("无法发送翻译请求。")?
            .write_all(text.as_bytes());
        if written.is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("发送翻译请求失败，请重试。".into());
        }
        let output = child
            .wait_with_output()
            .map_err(|_| "翻译请求失败，请重试。")?;
        if !output.status.success() {
            return Err("无法连接翻译服务，请检查网络或代理后重试。".into());
        }
        let value = serde_json::from_slice(&output.stdout)
            .map_err(|_| "翻译服务返回了无法识别的结果，请重试。")?;
        parse(value, target)
    })
    .await
    .map_err(|_| "翻译任务失败，请重试。".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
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
