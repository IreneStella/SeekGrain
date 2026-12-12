
/// Chinese: what the search ends with, after the particles the search box drops anyway.
const ZH_ENDS: &[&str] = &[
    "声音", "声", "叫", "鸣", "啼", "吠", "嚎", "响", "作响", "噪音", "噪声", "吱呀", "嗡嗡", "哗哗", "呼呼",
    "滴答", "轰鸣", "咆哮", "啁啾", "呱呱", "咩咩", "哞哞", "汪汪", "喵喵",
];
const ZH_NOT: &[&str] = &[
    "声明", "声卡", "声称", "声誉", "声望", "名声", "声道", "声母", "声调", "声学", "声乐", "声援", "声势", "无声",
    "声音设置", "声音设定", "大声", "小声", "尾声", "心声", "呼声", "响应", "影响", "响铃设置", "叫车", "叫号",
];
const ZH_TRAILING: &[&str] = &["的录音", "的音频", "的", "吧", "呢", "吗", "了", "啊"];

/// English: a sound word, or a verb people use for what they heard.
const EN_SOUND: &[&str] = &["sound", "sounds", "noise", "noises"];
const EN_NOT_AFTER: &[&str] = &[
    "settings", "setting", "card", "cards", "system", "systems", "design", "designer", "check", "bar", "bars", "proof",
    "engineer", "engineering", "level", "levels", "driver", "drivers", "quality", "advice", "decision", "decisions",
    "investment", "reasoning", "judgment", "mind", "bite", "bites", "track", "tracks", "cancelling", "canceling",
    "reduction", "ordinance", "complaint", "complaints", "barrier", "barriers", "insulation",
];
const EN_HEARD: &[&str] = &[
    "barking", "meowing", "mewing", "crowing", "chirping", "tweeting", "ringing", "howling", "buzzing", "humming", "croaking",
    "mooing", "honking", "splashing", "crackling", "knocking", "squeaking", "squeaky", "creaking", "whistling", "roaring",
    "rumbling", "chiming", "purring", "neighing", "bleating", "quacking", "hooting", "cooing", "dripping", "gurgling",
    "rustling", "thundering", "clapping", "cheering", "applauding", "snoring",
];

pub fn asks_for_a_sound(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() {
        return false;
    }
    if text.chars().any(|c| ('\u{3400}'..='\u{9fff}').contains(&c)) {
        return chinese(text);
    }
    english(text)
}

fn chinese(text: &str) -> bool {
    let compact: String = text.chars().filter(|c| !c.is_whitespace() && !c.is_ascii_punctuation()).collect();
    if ZH_NOT.iter().any(|word| compact.contains(word)) {
        return false;
    }
    let mut end = compact.as_str();
    loop {
        match ZH_TRAILING.iter().find(|tail| end.len() > tail.len() && end.ends_with(*tail)) {
            Some(tail) => end = &end[..end.len() - tail.len()],
            None => break,
        }
    }
    ZH_ENDS.iter().any(|word| end.ends_with(word))
}

fn english(text: &str) -> bool {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    words.iter().enumerate().any(|(at, word)| {
        if EN_SOUND.contains(&word.as_str()) {
            let next = words.get(at + 1).map(String::as_str);
            let before = at.checked_sub(1).and_then(|before| words.get(before)).map(String::as_str);
            // "sound settings", "noise complaint", "sound advice"; "a sound decision"; "safe and sound"
            !next.is_some_and(|next| EN_NOT_AFTER.contains(&next))
                && !matches!(before, Some("safe" | "and" | "sound"))
                && !(word.starts_with("sound") && matches!(next, Some("like" | "good" | "bad" | "right" | "familiar" | "great")))
        } else {
            EN_HEARD.contains(&word.as_str())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::asks_for_a_sound;

    #[test]
    fn sounds_asked_for_in_chinese() {
        for text in ["雨声", "打雷的声音", "狗叫", "猫叫声", "公鸡打鸣", "草丛里的虫鸣", "门轴吱呀作响", "敲门声", "乡间夜晚的声音", "洗碗机运转的嗡嗡声"] {
            assert!(asks_for_a_sound(text), "{text}");
        }
    }

    #[test]
    fn words_about_sound_that_do_not_ask_for_one_in_chinese() {
        for text in [
            "明川科技的律师声明",
            "外置声卡驱动怎么安装",
            "声卡没有声音时检查采样率",
            "古诗词里写雨声的名句赏析",
            "楼上装修噪音的投诉信",
            "海浪冲刷鹅卵石滩",
            "电脑声音设置",
            "影响因素",
            "",
        ] {
            assert!(!asks_for_a_sound(text), "{text}");
        }
    }

    #[test]
    fn sounds_asked_for_in_english() {
        for text in ["sound of rain falling", "a dog barking", "church bells ringing", "the sound of a dentist's drill", "traffic noise", "a goose honking"] {
            assert!(asks_for_a_sound(text), "{text}");
        }
    }

    #[test]
    fn words_about_sound_that_do_not_ask_for_one_in_english() {
        for text in [
            "sound settings for the meeting room speakers",
            "noise complaint letter",
            "sound card driver",
            "results of the dawn chorus bird count",
            "safe and sound",
            "a sound investment plan",
            "that sounds like a plan",
            "city skyline at night",
        ] {
            assert!(!asks_for_a_sound(text), "{text}");
        }
    }
}
