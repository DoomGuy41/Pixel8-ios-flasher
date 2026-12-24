//! iOS' languages, and how its settings write them. (Proven on the phone for fr-FR and fr_FR.)

/// What iOS 26.6.2's own screens are in, as iOS names them, with their names in English, in French and in themselves.
pub const IOS: [(&str, &str, &str, &str); 53] = [
    ("ar", "Arabic", "Arabe", "العربية"), ("bg", "Bulgarian", "Bulgare", "Български"), ("bn", "Bengali", "Bengali", "বাংলা"), ("ca", "Catalan", "Catalan", "Català"), ("cs", "Czech", "Tchèque", "Čeština"),
    ("da", "Danish", "Danois", "Dansk"), ("de", "German", "Allemand", "Deutsch"), ("el", "Greek", "Grec", "Ελληνικά"), ("en", "English", "Anglais", "English"),
    ("en-AU", "English (Australia)", "Anglais (Australie)", "English (Australia)"), ("en-GB", "English (UK)", "Anglais (Royaume-Uni)", "English (UK)"), ("es", "Spanish", "Espagnol", "Español"),
    ("es-419", "Spanish (Latin America)", "Espagnol (Amérique latine)", "Español (Latinoamérica)"), ("fi", "Finnish", "Finnois", "Suomi"), ("fr", "French", "Français", "Français"),
    ("fr-CA", "French (Canada)", "Français (Canada)", "Français (Canada)"), ("gu", "Gujarati", "Gujarati", "ગુજરાતી"), ("he", "Hebrew", "Hébreu", "עברית"), ("hi", "Hindi", "Hindi", "हिन्दी"),
    ("hr", "Croatian", "Croate", "Hrvatski"), ("hu", "Hungarian", "Hongrois", "Magyar"), ("id", "Indonesian", "Indonésien", "Bahasa Indonesia"), ("it", "Italian", "Italien", "Italiano"),
    ("ja", "Japanese", "Japonais", "日本語"), ("kk", "Kazakh", "Kazakh", "Қазақ тілі"), ("kn", "Kannada", "Kannada", "ಕನ್ನಡ"), ("ko", "Korean", "Coréen", "한국어"), ("lt", "Lithuanian", "Lituanien", "Lietuvių"),
    ("ml", "Malayalam", "Malayalam", "മലയാളം"), ("mr", "Marathi", "Marathi", "मराठी"), ("ms", "Malay", "Malais", "Bahasa Melayu"), ("nb", "Norwegian Bokmål", "Norvégien bokmål", "Norsk bokmål"),
    ("nl", "Dutch", "Néerlandais", "Nederlands"), ("or", "Odia", "Odia", "ଓଡ଼ିଆ"), ("pa", "Punjabi", "Pendjabi", "ਪੰਜਾਬੀ"), ("pl", "Polish", "Polonais", "Polski"),
    ("pt-BR", "Portuguese (Brazil)", "Portugais (Brésil)", "Português (Brasil)"), ("pt-PT", "Portuguese (Portugal)", "Portugais (Portugal)", "Português (Portugal)"),
    ("ro", "Romanian", "Roumain", "Română"), ("ru", "Russian", "Russe", "Русский"), ("sk", "Slovak", "Slovaque", "Slovenčina"), ("sl", "Slovenian", "Slovène", "Slovenščina"),
    ("sv", "Swedish", "Suédois", "Svenska"), ("ta", "Tamil", "Tamoul", "தமிழ்"), ("te", "Telugu", "Télougou", "తెలుగు"), ("th", "Thai", "Thaï", "ไทย"), ("tr", "Turkish", "Turc", "Türkçe"),
    ("uk", "Ukrainian", "Ukrainien", "Українська"), ("ur", "Urdu", "Ourdou", "اردو"), ("vi", "Vietnamese", "Vietnamien", "Tiếng Việt"), ("zh-Hans", "Chinese (Simplified)", "Chinois (simplifié)", "简体中文"),
    ("zh-Hant", "Chinese (Traditional, Taiwan)", "Chinois (traditionnel, Taïwan)", "繁體中文（台灣）"), ("zh-Hant-HK", "Chinese (Traditional, Hong Kong)", "Chinois (traditionnel, Hong Kong)", "繁體中文（香港）"),
];

pub fn there(language: &str) -> bool {
    IOS.iter().any(|l| l.0 == language)
}
/// Every region: (code, its name in English, in French)
pub fn regions() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    include_str!("regions.txt").lines().map(|l| {
        let mut p = l.split('|');
        (p.next().unwrap(), p.next().unwrap(), p.next().unwrap())
    })
}
pub fn region(code: &str) -> bool {
    code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase())
}

/// (AppleLanguages, AppleLocale) of a language of IOS in a region ("FR")
pub fn settings(language: &str, region: &str) -> (Vec<String>, String) {
    let script = ["Hans", "Hant"].into_iter().find(|s| language.contains(s));
    let own = language.contains('-') && !language.ends_with("Hans") && !language.ends_with("Hant"); // (it names its country already)
    let first = if own { language.to_string() } else { format!("{language}-{region}") };
    let base = language.split('-').next().unwrap();
    let locale = script.map_or(base.to_string(), |s| format!("{base}-{s}")) + "_" + region;
    let more = (first != "en-US").then(|| "en-US".to_string());
    ([first].into_iter().chain(more).collect(), locale)
}

/// The language of IOS and the region nearest to a computer's own ("fr-CA", "zh_Hant_TW.UTF-8"); English of the US if there is none.
pub fn nearest(locale: &str) -> (&'static str, String) {
    let parts: Vec<&str> = locale.split(['.', '@']).next().unwrap().split(['-', '_']).collect();
    let place = parts.iter().skip(1).find(|p| region(p)).copied().unwrap_or("");
    let hant = parts.contains(&"Hant") || place == "TW";
    let base = match parts[0] { "no" | "nn" => "nb", "iw" => "he", "in" => "id", p => p };
    let exact = format!("{base}-{place}");
    let want = match base {
        "zh" if ["HK", "MO"].contains(&place) => "zh-Hant-HK",
        "zh" if hant => "zh-Hant",
        "zh" => "zh-Hans",
        "pt" if ["BR", ""].contains(&place) => "pt-BR",
        "pt" => "pt-PT",
        "es" if !["ES", ""].contains(&place) => "es-419",
        _ if there(&exact) => &exact,
        _ => base,
    };
    let found = IOS.iter().find(|l| l.0 == want).map_or("en", |l| l.0);
    let usual = match found { "en" => "US", "ar" => "SA", "bn" | "gu" | "hi" | "kn" | "ml" | "mr" | "or" | "pa" | "ta" | "te" => "IN", "ca" => "ES", "cs" => "CZ", "da" => "DK", "el" => "GR", "en-AU" => "AU",
        "en-GB" => "GB", "es-419" => "MX", "fr-CA" => "CA", "he" => "IL", "ja" => "JP", "kk" => "KZ", "ko" => "KR", "ms" => "MY", "nb" => "NO", "pt-BR" => "BR", "pt-PT" => "PT", "sl" => "SI", "sv" => "SE",
        "uk" => "UA", "ur" => "PK", "vi" => "VN", "zh-Hans" => "CN", "zh-Hant" => "TW", "zh-Hant-HK" => "HK", _ => "" };
    let place = if !place.is_empty() { place.to_string() } else if usual.is_empty() { found.to_uppercase() } else { usual.into() };
    (found, place)
}

#[test]
fn choices() {
    for (l, want) in [("fr_FR.UTF-8", ("fr", "FR")), ("fr-CA", ("fr-CA", "CA")), ("fr-BE", ("fr", "BE")), ("zh-Hant-TW", ("zh-Hant", "TW")), ("zh_CN", ("zh-Hans", "CN")), ("zh-HK", ("zh-Hant-HK", "HK")), ("pt", ("pt-BR", "BR")),
        ("pt-AO", ("pt-PT", "AO")), ("es-MX", ("es-419", "MX")), ("nn-NO", ("nb", "NO")), ("eo", ("en", "US")), ("C", ("en", "US")), ("de", ("de", "DE")), ("sl-SI", ("sl", "SI"))] {
        assert_eq!(nearest(l), (want.0, want.1.to_string()), "{l}");
    }
    let s = |l, r| { let (a, b) = settings(l, r); (a.join(" "), b) };
    assert_eq!(s("fr", "FR"), ("fr-FR en-US".into(), "fr_FR".into()));
    assert_eq!(s("en", "US"), ("en-US".into(), "en_US".into()));
    assert_eq!(s("zh-Hant-HK", "HK"), ("zh-Hant-HK en-US".into(), "zh-Hant_HK".into()));
    assert_eq!(s("zh-Hans", "CN"), ("zh-Hans-CN en-US".into(), "zh-Hans_CN".into()));
}
