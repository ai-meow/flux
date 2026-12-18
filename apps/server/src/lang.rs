//! One name per language. Radarr and Sonarr write "Korean", files write "kor" or "ko".

/// Two-letter code, the name the *arrs use, the three-letter codes found in files.
const LANGUAGES: [(&str, &str, &[&str]); 40] = [
    ("en", "english", &["eng"]),
    ("fr", "french", &["fre", "fra"]),
    ("ko", "korean", &["kor"]),
    ("ja", "japanese", &["jpn"]),
    ("it", "italian", &["ita"]),
    ("es", "spanish", &["spa"]),
    ("de", "german", &["ger", "deu"]),
    ("pt", "portuguese", &["por"]),
    ("zh", "chinese", &["chi", "zho", "cmn", "yue"]),
    ("zh", "mandarin", &[]),
    ("zh", "cantonese", &[]),
    ("ru", "russian", &["rus"]),
    ("nl", "dutch", &["dut", "nld"]),
    ("nl", "flemish", &[]),
    ("sv", "swedish", &["swe"]),
    ("da", "danish", &["dan"]),
    ("no", "norwegian", &["nor", "nob"]),
    ("fi", "finnish", &["fin"]),
    ("is", "icelandic", &["ice", "isl"]),
    ("pl", "polish", &["pol"]),
    ("cs", "czech", &["cze", "ces"]),
    ("hu", "hungarian", &["hun"]),
    ("ro", "romanian", &["rum", "ron"]),
    ("el", "greek", &["gre", "ell"]),
    ("tr", "turkish", &["tur"]),
    ("ar", "arabic", &["ara"]),
    ("he", "hebrew", &["heb"]),
    ("fa", "persian", &["per", "fas"]),
    ("hi", "hindi", &["hin"]),
    ("bn", "bengali", &["ben"]),
    ("ta", "tamil", &["tam"]),
    ("th", "thai", &["tha"]),
    ("vi", "vietnamese", &["vie"]),
    ("id", "indonesian", &["ind"]),
    ("uk", "ukrainian", &["ukr"]),
    ("bg", "bulgarian", &["bul"]),
    ("sr", "serbian", &["srp"]),
    ("hr", "croatian", &["hrv"]),
    ("ca", "catalan", &["cat"]),
    ("tl", "tagalog", &["tgl", "fil"]),
];

/// "Korean", "kor" and "ko" are all "ko"; a regional form ("Portuguese (Brazil)", "pt-BR")
/// is its language. Nothing for "und" or a language not in the list.
pub fn code(raw: &str) -> Option<&'static str> {
    let raw = raw.trim().to_ascii_lowercase();
    let word = raw.split(['-', '_', ' ', '(']).next().unwrap_or_default();
    LANGUAGES
        .iter()
        .find(|(two, name, three)| *two == word || *name == word || three.contains(&word))
        .map(|(two, ..)| *two)
}

#[cfg(test)]
mod tests {
    use super::code;

    #[test]
    fn a_language_has_one_code_however_it_is_written() {
        for written in ["Korean", "kor", "ko", "KO"] {
            assert_eq!(code(written), Some("ko"));
        }
        assert_eq!(code("fre"), Some("fr"));
        assert_eq!(code("Portuguese (Brazil)"), Some("pt"));
        assert_eq!(code("pt-BR"), Some("pt"));
        assert_eq!(code("Cantonese"), Some("zh"));
        assert_eq!(code("und"), None);
        assert_eq!(code(""), None);
    }
}
