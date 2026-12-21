use std::collections::HashSet;

use crate::model::{Command, CommandKind};

#[path = "pinyin_table.rs"]
mod table;

const NAMES: &[(&str, &str)] = &[
    ("微信", "wei xin"),
    ("企业微信", "qi ye wei xin"),
    ("设置", "she zhi"),
    ("系统设置", "xi tong she zhi"),
    ("系统偏好设置", "xi tong pian hao she zhi"),
    ("备忘录", "bei wang lu"),
    ("日历", "ri li"),
    ("计算器", "ji suan qi"),
    ("邮件", "you jian"),
    ("地图", "di tu"),
    ("信息", "xin xi"),
    ("提醒事项", "ti xing shi xiang"),
    ("通讯录", "tong xun lu"),
    ("照片", "zhao pian"),
    ("音乐", "yin yue"),
    ("时钟", "shi zhong"),
    ("天气", "tian qi"),
    ("终端", "zhong duan"),
    ("活动监视器", "huo dong jian shi qi"),
    ("磁盘工具", "ci pan gong ju"),
    ("访达", "fang da"),
    ("预览", "yu lan"),
    ("文本编辑", "wen ben bian ji"),
    ("快捷指令", "kuai jie zhi ling"),
    ("截图", "jie tu"),
    ("截屏", "jie ping"),
    ("录音机", "lu yin ji"),
    ("语音备忘录", "yu yin bei wang lu"),
    ("记事本", "ji shi ben"),
    ("画图", "hua tu"),
    ("任务管理器", "ren wu guan li qi"),
    ("文件资源管理器", "wen jian zi yuan guan li qi"),
    ("控制面板", "kong zhi mian ban"),
    ("浏览器", "liu lan qi"),
    ("谷歌浏览器", "gu ge liu lan qi"),
    ("飞书", "fei shu"),
    ("钉钉", "ding ding"),
    ("腾讯会议", "teng xun hui yi"),
    ("腾讯视频", "teng xun shi pin"),
    ("网易云音乐", "wang yi yun yin yue"),
    ("百度网盘", "bai du wang pan"),
    ("阿里云盘", "a li yun pan"),
    ("哔哩哔哩", "bi li bi li"),
    ("剪映", "jian ying"),
    ("剪映专业版", "jian ying zhuan ye ban"),
    ("有道词典", "you dao ci dian"),
    ("词典", "ci dian"),
    ("翻译", "fan yi"),
    ("密码", "mi ma"),
    ("便笺", "bian jian"),
    ("无边记", "wu bian ji"),
];

/// Longest field, in characters, that is expanded into pinyin keywords.
const MAX_FIELD_CHARS: usize = 24;
/// Hard cap on generated keywords per command, to keep the index small.
const MAX_KEYWORDS: usize = 12;

/// Tone-less readings of a Han character, most common reading first.
fn readings(character: char) -> Option<&'static [u16]> {
    if (character as u32) > 0xFFFF {
        return None;
    }
    let position = table::CODEPOINTS
        .binary_search(&(character as u32 as u16))
        .ok()?;
    let start = position * 3;
    let slots = &table::READINGS[start..start + 3];
    let used = slots
        .iter()
        .position(|value| *value == table::NONE)
        .unwrap_or(slots.len());
    if used == 0 {
        None
    } else {
        Some(&slots[..used])
    }
}

/// Single-character spellings kept as slices of this literal so that ASCII
/// characters can be folded to lowercase without any allocation.
const ASCII_SPELLINGS: &str = "0123456789abcdefghijklmnopqrstuvwxyz";

/// One token of a title and its accepted spellings, most common first.
struct Token {
    /// True for a Han character; an ASCII letter or digit never needs the
    /// polyphonic variants below.
    han: bool,
    spellings: Vec<&'static str>,
}

/// Spellings accepted for one character of a title: pinyin readings for Han
/// characters, the lowercased character itself for ASCII letters and digits.
fn token(character: char) -> Option<Token> {
    if let Some(slots) = readings(character) {
        return Some(Token {
            han: true,
            spellings: slots
                .iter()
                .map(|slot| table::SYLLABLES[*slot as usize])
                .collect(),
        });
    }
    // "QQ音乐" and "qq音乐" must behave the same.
    let position = ASCII_SPELLINGS.find(character.to_ascii_lowercase())?;
    Some(Token {
        han: false,
        spellings: vec![&ASCII_SPELLINGS[position..position + 1]],
    })
}

pub(super) fn expand(mut command: Command) -> Command {
    if command.kind != CommandKind::App {
        return command;
    }
    let mut generated = Vec::new();
    for field in std::iter::once(&command.title).chain(&command.keywords) {
        if field.is_ascii() {
            continue;
        }
        for keyword in field_keywords(field) {
            if generated.len() >= MAX_KEYWORDS {
                break;
            }
            if !generated.contains(&keyword) && !command.keywords.contains(&keyword) {
                generated.push(keyword);
            }
        }
    }
    command.keywords.extend(generated);
    command
}

/// Appends the full pinyin and the initials of one reading sequence, keeping
/// duplicates out and never exceeding `MAX_KEYWORDS`.
fn record(sequence: &[&'static str], seen: &mut HashSet<String>, keywords: &mut Vec<String>) {
    let full: String = sequence.concat();
    let initials: String = sequence
        .iter()
        .filter_map(|word| word.chars().next())
        .collect();
    for value in [full, initials] {
        if keywords.len() < MAX_KEYWORDS && seen.insert(value.clone()) {
            keywords.push(value);
        }
    }
}

/// Pinyin keywords for one title or keyword field: full pinyin and initials,
/// for the default reading and for alternative readings of polyphones.
fn field_keywords(field: &str) -> Vec<String> {
    let trimmed = field.trim();
    if trimmed.is_ascii() || trimmed.chars().count() > MAX_FIELD_CHARS {
        return Vec::new();
    }
    if let Some((_, syllables)) = NAMES.iter().find(|(name, _)| *name == trimmed) {
        let initials: String = syllables
            .split_whitespace()
            .filter_map(|word| word.chars().next())
            .collect();
        return vec![syllables.replace(' ', ""), initials];
    }

    let mut tokens: Vec<Token> = Vec::new();
    for character in trimmed.chars() {
        if let Some(token) = token(character) {
            tokens.push(token);
        }
    }
    // A field without a Han character (kana, emoji, …) gains nothing here.
    if !tokens.iter().any(|token| token.han) {
        return Vec::new();
    }

    let mut seen = HashSet::new();
    let mut keywords = Vec::new();
    let primary: Vec<&'static str> = tokens.iter().map(|token| token.spellings[0]).collect();
    record(&primary, &mut seen, &mut keywords);

    // Alternative readings: swap one polyphonic character at a time instead of
    // enumerating the full cross product, which would explode for long titles.
    'variants: for (position, token) in tokens.iter().enumerate() {
        for alternative in token.spellings.iter().skip(1) {
            if keywords.len() >= MAX_KEYWORDS {
                break 'variants;
            }
            let mut sequence = primary.clone();
            sequence[position] = *alternative;
            record(&sequence, &mut seen, &mut keywords);
        }
    }
    keywords
}

#[cfg(test)]
mod tests {
    use super::{field_keywords, table};
    use crate::fuzzy::Sensitivity;
    use crate::index::{CommandIndex, UsageMap};
    use crate::model::Command;

    fn search(index: &CommandIndex, query: &str) -> Vec<String> {
        index
            .search(query, Sensitivity::Medium, &UsageMap::new(), 0, 10)
            .into_iter()
            .map(|entry| entry.command.title.clone())
            .collect()
    }

    #[test]
    fn han_words_outside_the_curated_list_expand() {
        // Synthetic titles that are not part of the curated `NAMES` list.
        let cases: &[(&str, &str, &str)] = &[
            ("下载管理器", "xiazaiguanliqi", "xzglq"),
            ("屏幕快照", "pingmukuaizhao", "pmkz"),
            ("钥匙串", "yaoshichuan", "ysc"),
            ("字体册", "zitice", "ztc"),
            ("照片图库", "zhaopiantuku", "zptk"),
            ("网盘同步", "wangpantongbu", "wptb"),
            ("视频剪辑", "shipinjianji", "spjj"),
            ("天气预报", "tianqiyubao", "tqyb"),
            ("远程桌面", "yuanchengzhuomian", "yczm"),
            ("自动更新", "zidonggengxin", "zdgx"),
            ("电子书阅读", "dianzishuyuedu", "dzsyd"),
            ("录音转文字", "luyinzhuanwenzi", "lyzwz"),
        ];
        for (title, full, initials) in cases {
            let keywords = field_keywords(title);
            assert_eq!(
                keywords.first().map(String::as_str),
                Some(*full),
                "full pinyin of {title}"
            );
            assert!(
                keywords.iter().any(|value| value == initials),
                "initials of {title}: {keywords:?}"
            );
        }
    }

    #[test]
    fn generic_words_are_found_by_pinyin_and_initials() {
        let index = CommandIndex::new(vec![
            Command::app("app:dl", None, "下载管理器"),
            Command::app("app:shot", None, "屏幕快照"),
            Command::app("app:font", None, "字体册"),
            Command::app("app:sync", None, "网盘同步"),
        ]);
        for (query, title) in [
            ("xiazaiguanliqi", "下载管理器"),
            ("xzglq", "下载管理器"),
            ("XZGL", "下载管理器"),
            ("pingmukuaizhao", "屏幕快照"),
            ("pmkz", "屏幕快照"),
            ("zitice", "字体册"),
            ("ztc", "字体册"),
            ("wangpan", "网盘同步"),
            ("wptb", "网盘同步"),
        ] {
            assert_eq!(search(&index, query)[0], title, "query {query}");
        }
    }

    #[test]
    fn keywords_of_an_app_expand_like_its_title() {
        let command = Command::app("notes", None, "Notes").with_keywords(vec!["录音转文字".into()]);
        let index = CommandIndex::new(vec![command]);
        for query in ["luyinzhuanwenzi", "lyzwz", "LYZW"] {
            assert_eq!(search(&index, query)[0], "Notes", "query {query}");
        }
    }

    #[test]
    fn polyphones_answer_to_every_common_reading() {
        let index = CommandIndex::new(vec![
            Command::app("app:bank", None, "银行助手"),
            Command::app("app:giraffe", None, "长颈鹿"),
            Command::app("app:again", None, "重新加载"),
        ]);
        for (query, title) in [
            ("yinhang", "银行助手"),
            ("yinxing", "银行助手"),
            ("yh", "银行助手"),
            ("changjinglu", "长颈鹿"),
            ("zhangjinglu", "长颈鹿"),
            ("cjl", "长颈鹿"),
            ("chongxinjiazai", "重新加载"),
            ("zhongxinjiazai", "重新加载"),
            ("cxjz", "重新加载"),
        ] {
            assert_eq!(search(&index, query)[0], title, "query {query}");
        }
    }

    #[test]
    fn the_default_reading_of_a_polyphone_is_the_frequent_one() {
        assert_eq!(field_keywords("长颈鹿")[0], "zhangjinglu");
        let keywords = field_keywords("音乐播放器");
        assert_eq!(keywords[0], "yinlebofangqi");
        assert!(keywords.iter().any(|value| value == "yinyuebofangqi"));
    }

    #[test]
    fn mixed_scripts_keep_their_ascii_part() {
        let keywords = field_keywords("QQ音乐");
        assert!(keywords.iter().any(|value| value == "qqyinyue"));
        assert!(keywords.iter().any(|value| value == "qqyy"));
        let keywords = field_keywords("7天备份");
        assert!(keywords.iter().any(|value| value == "7tianbeifen"));
    }

    #[test]
    fn curated_names_keep_their_curated_reading() {
        // 乐 would default to "le"; the curated list knows it is "yue" here.
        assert_eq!(
            field_keywords("网易云音乐"),
            vec!["wangyiyunyinyue".to_string(), "wyyyy".to_string()]
        );
    }

    #[test]
    fn every_curated_name_still_expands_as_before() {
        assert_eq!(super::NAMES.len(), 51);
        for (name, syllables) in super::NAMES {
            let expected_initials: String = syllables
                .split_whitespace()
                .filter_map(|word| word.chars().next())
                .collect();
            assert_eq!(
                field_keywords(name),
                vec![syllables.replace(' ', ""), expected_initials],
                "curated name {name}"
            );
        }
    }

    #[test]
    fn ascii_and_other_scripts_are_left_alone() {
        assert!(field_keywords("Visual Studio Code").is_empty());
        assert!(field_keywords("カタカナ").is_empty());
        assert!(!field_keywords("🦊 浏览器扩展").is_empty());
        let index = CommandIndex::new(vec![
            Command::app("app:xcode", None, "Xcode"),
            Command::app("app:vs", None, "Visual Studio Code"),
        ]);
        assert_eq!(search(&index, "vsc")[0], "Visual Studio Code");
        assert_eq!(search(&index, "xco")[0], "Xcode");
        assert!(search(&index, "xzglq").is_empty());
    }

    #[test]
    fn ambiguous_initials_sort_deterministically() {
        let index = CommandIndex::new(vec![
            Command::app("app:z", None, "桌面时钟"),
            Command::app("app:a", None, "备份助手"),
            Command::app("app:b", None, "标签中心"),
        ]);
        let first = search(&index, "zmsz");
        assert_eq!(first, search(&index, "zmsz"));
        assert_eq!(first[0], "桌面时钟");
        // 备份助手 -> bfzs and 标签中心 -> bqzx both answer to "bz".
        let shared = search(&index, "bz");
        assert_eq!(shared, search(&index, "bz"));
        assert!(shared.contains(&"备份助手".to_string()));
        assert!(shared.contains(&"标签中心".to_string()));
    }

    #[test]
    fn very_long_titles_are_not_expanded() {
        let title: String = "长".repeat(40);
        assert!(field_keywords(&title).is_empty());
        let index = CommandIndex::new(vec![Command::app("long", None, title)]);
        assert!(index.find("app:long").expect("command").keywords.is_empty());
    }

    #[test]
    fn upsert_expands_new_titles_too() {
        let mut index = CommandIndex::new(Vec::new());
        index.upsert(Command::app("app:shot", None, "屏幕快照"));
        assert_eq!(search(&index, "pmkz")[0], "屏幕快照");
        index.upsert(Command::app("app:shot", None, "屏幕截图"));
        assert_eq!(search(&index, "pmjt")[0], "屏幕截图");
        assert!(search(&index, "pmkz").is_empty());
    }

    #[test]
    fn table_is_sorted_and_holds_ascii_syllables() {
        assert!(
            table::CODEPOINTS.windows(2).all(|pair| pair[0] < pair[1]),
            "code points must stay sorted for the binary search"
        );
        assert_eq!(table::CODEPOINTS.len() * 3, table::READINGS.len());
        assert_eq!(table::CODEPOINTS.len(), 6763, "GB2312 levels 1 and 2");
        for syllable in table::SYLLABLES {
            assert!(!syllable.is_empty());
            assert!(
                syllable.chars().all(|value| value.is_ascii_lowercase()),
                "syllable {syllable} must be tone-less lowercase ascii"
            );
        }
        let covered: std::collections::HashSet<char> = table::CODEPOINTS
            .iter()
            .filter_map(|codepoint| char::from_u32(*codepoint as u32))
            .collect();
        for character in "微设置备忘录计算器终端访达预览截图翻译密码词典".chars()
        {
            assert!(
                covered.contains(&character),
                "{character} must be in the table"
            );
        }
    }

    #[test]
    fn generic_pinyin_search_budget() {
        let titles = ["下载管理器", "屏幕快照", "网盘同步", "视频剪辑", "远程桌面"];
        let started = std::time::Instant::now();
        let commands = (0..10_000)
            .map(|number| {
                let title = if number % 5 == 0 {
                    titles[(number / 5) % titles.len()].to_owned()
                } else {
                    format!("Application Number {number}")
                };
                Command::app(format!("app-{number}"), None, title)
            })
            .collect();
        let index = CommandIndex::new(commands);
        let built = started.elapsed();
        println!("Build with generic pinyin expansion: {built:?}");
        let usage = UsageMap::new();
        let mut durations = Vec::new();
        for query in ["xzglq", "pmkz", "wptb", "spjj", "yczm", "app12"]
            .iter()
            .cycle()
            .take(30)
        {
            let started = std::time::Instant::now();
            let results = index.search(query, Sensitivity::Medium, &usage, 0, 50);
            durations.push(started.elapsed());
            assert!(!results.is_empty(), "query {query}");
        }
        durations.sort();
        let median = durations[15];
        let p95 = durations[28];
        println!("Generic pinyin 10k: median {median:?}, p95 {p95:?}");
        let budget = if cfg!(debug_assertions) { 80 } else { 20 };
        assert!(
            p95 < std::time::Duration::from_millis(budget),
            "p95 too slow: {p95:?} (budget {budget} ms)"
        );
        let build_budget = if cfg!(debug_assertions) { 4000 } else { 800 };
        assert!(
            built < std::time::Duration::from_millis(build_budget),
            "index build too slow: {built:?} (budget {build_budget} ms)"
        );
    }
}
