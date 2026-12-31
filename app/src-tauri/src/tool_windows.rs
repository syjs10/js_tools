#[derive(Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WindowTool {
    FileSearch,
    Lan,
    Mindmap,
    Whiteboard,
    Qrcode,
    Json,
    Diff,
    Clipboard,
    Base64,
    Url,
    Timestamp,
    Translate,
    Chrome,
    DataConvert,
    WordCount,
    TokenCount,
    Regex,
    Uuid,
    Hash,
    BaseConvert,
    Yaml,
    Markdown,
    Meme,
    Todo,
}
impl WindowTool {
    pub fn metadata(&self) -> (&'static str, &'static str) {
        match self {
            Self::FileSearch => ("file-search", "文件检索 · JSTools"),
            Self::Lan => ("lan", "内网互传 · JSTools"),
            Self::Mindmap => ("mindmap", "脑图 · JSTools"),
            Self::Whiteboard => ("whiteboard", "白板 · JSTools"),
            Self::Qrcode => ("qrcode", "二维码 · JSTools"),
            Self::Json => ("json", "JSON 编辑器 · JSTools"),
            Self::Diff => ("diff", "文本 Diff · JSTools"),
            Self::Clipboard => ("clipboard", "剪贴板历史 · JSTools"),
            Self::Base64 => ("base64", "Base64 编解码 · JSTools"),
            Self::Url => ("url", "URL 编解码 · JSTools"),
            Self::Timestamp => ("timestamp", "时间戳转换 · JSTools"),
            Self::Translate => ("translate", "文本翻译 · JSTools"),
            Self::Chrome => ("chrome", "Chrome 搜索 · JSTools"),
            Self::DataConvert => ("data-convert", "数据格式转换 · JSTools"),
            Self::WordCount => ("word-count", "字数统计 · JSTools"),
            Self::TokenCount => ("token-count", "Token 计算 · JSTools"),
            Self::Regex => ("regex", "RegEx 测试器 · JSTools"),
            Self::Uuid => ("uuid", "UUID 生成器 · JSTools"),
            Self::Hash => ("hash", "哈希生成器 · JSTools"),
            Self::BaseConvert => ("base-convert", "进制转换 · JSTools"),
            Self::Yaml => ("yaml", "YAML 格式化 · JSTools"),
            Self::Meme => ("meme", "表情包搜索 · JSTools"),
            Self::Todo => ("todo", "Todo List · JSTools"),
            Self::Markdown => ("markdown", "Markdown 预览 · JSTools"),
        }
    }
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct ToolDocument {
    pub tool: WindowTool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<serde_json::Value>,
}
impl ToolDocument {
    pub fn validate(&self) -> Result<(), String> {
        let valid = match self.tool {
            WindowTool::Diff => self.left.is_some() && self.right.is_some(),
            WindowTool::Clipboard => true,
            _ => self.text.is_some(),
        };
        if !valid || self.state.as_ref().is_some_and(|state| !state.is_object()) {
            return Err("独立窗口内容无效。".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_tools_accept_independent_documents_and_keep_snapshot_options() {
        for id in [
            "json",
            "base64",
            "url",
            "timestamp",
            "translate",
            "chrome",
            "data-convert",
            "word-count",
            "token-count",
            "regex",
            "uuid",
            "hash",
            "base-convert",
            "yaml",
            "markdown",
            "meme",
            "todo",
        ] {
            let value = serde_json::json!({"tool":id,"text":"中文🚀\n","state":{"operationId":"yaml-to-go","pattern":"(?<name>\\w+)","values":["existing UUID"]}});
            let document: ToolDocument = serde_json::from_value(value.clone()).unwrap();
            assert!(document.validate().is_ok());
            assert_eq!(document.tool.metadata().0, id);
            assert_eq!(serde_json::to_value(document).unwrap(), value);
        }
    }
    #[test]
    fn incomplete_or_unsupported_documents_are_rejected() {
        for value in [
            serde_json::json!({"tool":"diff","left":"a"}),
            serde_json::json!({"tool":"yaml"}),
            serde_json::json!({"tool":"hash","text":"","state":[]}),
        ] {
            assert!(serde_json::from_value::<ToolDocument>(value)
                .unwrap()
                .validate()
                .is_err());
        }
        assert!(serde_json::from_value::<ToolDocument>(
            serde_json::json!({"tool":"shell","text":""})
        )
        .is_err());
        for value in [
            serde_json::json!({"tool":"clipboard"}),
            serde_json::json!({"tool":"diff","left":"before\n","right":"after\t"}),
        ] {
            assert!(serde_json::from_value::<ToolDocument>(value)
                .unwrap()
                .validate()
                .is_ok());
        }
    }
}
