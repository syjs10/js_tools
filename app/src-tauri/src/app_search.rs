// Application names are indexed separately from Chrome page titles and URLs.
pub fn compact(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn contains_han(value: &str) -> bool {
    value.chars().any(|ch| matches!(ch as u32, 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff | 0x20000..=0x323af))
}

pub fn score(query: &str, name: &str, aliases: &[String]) -> Option<i64> {
    let terms: Vec<_> = query
        .split_whitespace()
        .map(compact)
        .filter(|term| !term.is_empty())
        .collect();
    if terms.is_empty() {
        return None;
    }
    let names: Vec<_> = std::iter::once(name)
        .chain(aliases.iter().map(String::as_str))
        .map(compact)
        .filter(|name| !name.is_empty())
        .collect();
    if !terms
        .iter()
        .all(|term| names.iter().any(|name| name.contains(term)))
    {
        return None;
    }
    let query = compact(query);
    Some(
        names
            .iter()
            .map(|name| {
                if name == &query {
                    1000
                } else if name.starts_with(&query) {
                    800
                } else if name.contains(&query) {
                    600
                } else {
                    300
                }
            })
            .max()
            .unwrap_or(300),
    )
}

pub fn common_names(identifier: &str) -> &'static [&'static str] {
    match identifier {
        "com.tencent.xinWeChat" => &["微信", "WeChat"],
        "com.tencent.qq" | "com.tencent.mqq" => &["QQ", "腾讯QQ"],
        "com.bytedance.lark" => &["飞书", "Lark", "Feishu"],
        "com.google.Chrome" | "com.google.Chrome.canary" => &["谷歌浏览器", "Chrome"],
        "com.apple.systempreferences" => &["系统设置", "系统偏好设置"],
        "com.apple.finder" => &["访达", "Finder"],
        "com.apple.Terminal" => &["终端", "Terminal"],
        "com.apple.ActivityMonitor" => &["活动监视器"],
        "com.apple.calculator" => &["计算器"],
        "com.apple.Music" => &["音乐", "yinyue", "yy"],
        "com.apple.mail" => &["邮件"],
        "com.apple.iCal" => &["日历"],
        "com.apple.Notes" => &["备忘录"],
        "com.apple.reminders" => &["提醒事项"],
        "com.apple.Preview" => &["预览"],
        "com.apple.TextEdit" => &["文本编辑"],
        "com.apple.Photos" => &["照片"],
        "com.apple.ScreenCaptureUI" => &["截屏", "截图"],
        "com.apple.Shortcuts" => &["快捷指令"],
        "com.apple.VoiceMemos" => &["语音备忘录"],
        "com.apple.Dictionary" => &["词典"],
        "com.apple.DiskUtility" => &["磁盘工具"],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_chinese_pinyin_initials_and_english_names() {
        let aliases =
            ["微信", "wei xin", "weixin", "wx", "com.tencent.xinWeChat"].map(str::to_owned);
        for query in [
            "微信", "微", "weixin", "wei xin", "WEIXIN", "wx", "WeChat", "wei chat",
        ] {
            assert!(score(query, "WeChat", &aliases).is_some(), "{query}");
        }
        assert!(score("absent", "WeChat", &aliases).is_none());
        assert!(score("%@", "WeChat", &aliases).is_none());
    }
    #[test]
    fn exact_aliases_rank_above_prefix_and_containment() {
        let exact = score("wx", "WeChat", &["wx".into()]).unwrap();
        assert!(exact > score("wx", "wxwork", &[]).unwrap());
        assert!(score("wx", "wxwork", &[]).unwrap() > score("wx", "mywxwork", &[]).unwrap());
        assert!(score("系统设置", "System Settings", &["系统设置".into()]).is_some());
    }
}
