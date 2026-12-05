//! Broad VNI coverage: every letter, a few hundred syllables in several typing
//! orders, undo, literal digits, casing and Backspace.

use crate::engine::tests::typed;

/// (letter, vowel mark digit) for every Vietnamese vowel family, with its six
/// tone forms in the order plain, sắc, huyền, hỏi, ngã, nặng.
const FAMILIES: [(&str, &str); 12] = [
    ("a", "aáàảãạ"),
    ("a8", "ăắằẳẵặ"),
    ("a6", "âấầẩẫậ"),
    ("e", "eéèẻẽẹ"),
    ("e6", "êếềểễệ"),
    ("i", "iíìỉĩị"),
    ("o", "oóòỏõọ"),
    ("o6", "ôốồổỗộ"),
    ("o7", "ơớờởỡợ"),
    ("u", "uúùủũụ"),
    ("u7", "ưứừửữự"),
    ("y", "yýỳỷỹỵ"),
];

/// Syllables covering every rhyme shape.
const WORDS: &str = "
    ba bá bà bả bã bạ ăn ắt âm ấm em ếch ít ong ông ơn út ưng ý
    an anh ách ai ao au âu ay ây eo êu ia iu oi ôi ơi ua ui ưa ưi ưu
    hoa hoà hoá hoả hoạ khoẻ xoè loé thuỷ huỷ tuỳ uỷ luỵ
    hoàn toán loãng ngoằn xoăn hoặc loét khoét quét thuế huệ tuần luật xuân khuân
    huynh suýt quýt huých tuýp khuỷu khuya oai ngoài xoáy loay hoay ngoéo khoèo
    quá quà quả quạ quê quế quen quét quý quỳnh quơ quở quân quyên quyết quanh quăng
    gì già giá giả giã giữ giữa giường giết giếng giỏi giọt giục giúp giấy
    mua múa mùa của cũng chùa lúa tủa mưa mứa cửa lửa ngựa chữa thừa
    chào cáo mèo béo kéo đèo táy máy chạy này cây mấy thấy
    tiếng tiền tiết kiến chiều nhiều hiểu yêu yến yểu miếng biển
    tuyền tuyết chuyện nguyễn khuyên thuyền
    người ngươi rượu hươu bướu được đường đương nước lược mượn vườn ướt ươm
    thương thường thưởng thượng thuở lưu cứu hữu ngửi gửi chửi
    muốn muộn cuốn buồn chuông luống ruộng tuổi cuối nuôi
    đi đã đủ đúng đầy đỏ đen đồng độc đặc đẹp địa điều điểm
    nghĩa nghiêng nghề nghỉ ghế ghi khỏi khoảng
    việt nam tôi bạn mình không những cũng vẫn sẽ rất lắm quá
    boong xoong toòng
";

/// VNI keys of one precomposed letter: base, mark digit, tone digit.
fn decompose(c: char) -> (char, Option<char>, Option<char>) {
    let lower = c.to_lowercase().next().unwrap();
    let base = |b: char| {
        if c == lower {
            b
        } else {
            b.to_ascii_uppercase()
        }
    };
    if lower == 'đ' {
        return (base('d'), Some('9'), None);
    }
    for (keys, forms) in FAMILIES {
        if let Some(tone) = forms.chars().position(|f| f == lower) {
            let mut keys = keys.chars();
            let letter = base(keys.next().unwrap());
            let tone = char::from_digit(tone as u32, 10).filter(|&t| t != '0');
            return (letter, keys.next(), tone);
        }
    }
    (c, None, None)
}

#[derive(Debug, Clone, Copy)]
enum Style {
    /// `duong972`
    MarksThenTone,
    /// `duong297`
    ToneThenMarks,
    /// `d9u7o7ng2`
    MarkAfterLetterToneLast,
    /// `d9u7o72ng`
    EverythingAfterLetter,
}

fn vni(word: &str, style: Style) -> String {
    let parts: Vec<_> = word.chars().map(decompose).collect();
    let mut marks = String::new();
    let mut tone = String::new();
    for (i, &(_, mark, t)) in parts.iter().enumerate() {
        if let Some(m) = mark {
            // One 7 horns both letters of "ươ".
            let second_horn = m == '7' && i > 0 && parts[i - 1].1 == Some('7');
            if !second_horn {
                marks.push(m);
            }
        }
        tone.extend(t);
    }
    let letters: String = parts.iter().map(|p| p.0).collect();
    match style {
        Style::MarksThenTone => format!("{letters}{marks}{tone}"),
        Style::ToneThenMarks => format!("{letters}{tone}{marks}"),
        Style::MarkAfterLetterToneLast | Style::EverythingAfterLetter => {
            let mut out = String::new();
            for (i, &(letter, mark, t)) in parts.iter().enumerate() {
                out.push(letter);
                // For "ươ" typed in place, one 7 after the o is enough.
                let first_horn = mark == Some('7')
                    && letter.eq_ignore_ascii_case(&'u')
                    && parts.get(i + 1).is_some_and(|n| n.1 == Some('7'));
                if !first_horn {
                    out.extend(mark);
                }
                if matches!(style, Style::EverythingAfterLetter) {
                    out.extend(t);
                }
            }
            if matches!(style, Style::MarkAfterLetterToneLast) {
                out.push_str(&tone);
            }
            out
        }
    }
}

fn capitalise(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn check_words(style: Style) {
    let mut failures = Vec::new();
    for word in WORDS.split_whitespace() {
        for word in [word.to_string(), capitalise(word), word.to_uppercase()] {
            let keys = vni(&word, style);
            let got = typed(&keys);
            if got != word {
                failures.push(format!("{keys} -> {got}, want {word}"));
            }
        }
    }
    assert!(failures.is_empty(), "{style:?}:\n{}", failures.join("\n"));
}

#[test]
fn words_marks_then_tone() {
    check_words(Style::MarksThenTone);
}

#[test]
fn words_tone_then_marks() {
    check_words(Style::ToneThenMarks);
}

#[test]
fn words_mark_after_letter() {
    check_words(Style::MarkAfterLetterToneLast);
}

#[test]
fn words_everything_after_letter() {
    check_words(Style::EverythingAfterLetter);
}

#[test]
fn every_vowel_takes_every_tone() {
    for (keys, forms) in FAMILIES {
        for (tone, want) in forms.chars().enumerate() {
            let input = if tone == 0 {
                keys.to_string()
            } else {
                format!("{keys}{tone}")
            };
            assert_eq!(typed(&input), want.to_string(), "input {input}");
            let upper = input.to_uppercase();
            assert_eq!(
                typed(&upper),
                want.to_uppercase().to_string(),
                "input {upper}"
            );
        }
    }
    assert_eq!(typed("d9"), "đ");
    assert_eq!(typed("D9"), "Đ");
}

#[test]
fn a_new_tone_replaces_the_old_one() {
    for first in 1..=5 {
        for second in (1..=5).filter(|&s| s != first) {
            let want = "aáàảãạ".chars().nth(second).unwrap();
            assert_eq!(typed(&format!("a{first}{second}")), want.to_string());
        }
    }
}

#[test]
fn zero_removes_the_tone_and_keeps_the_marks() {
    for (input, want) in [
        ("a10", "a"),
        ("a610", "â"),
        ("nguoi720", "ngươi"),
        ("a102", "à"),
    ] {
        assert_eq!(typed(input), want, "input {input}");
    }
}

#[test]
fn a_new_mark_replaces_the_old_one() {
    for (input, want) in [
        ("a68", "ă"),
        ("a86", "â"),
        ("o67", "ơ"),
        ("o76", "ô"),
        ("a186", "ấ"),
    ] {
        assert_eq!(typed(input), want, "input {input}");
    }
}

#[test]
fn repeating_a_digit_undoes_it() {
    for (input, want) in [
        ("a11", "a1"),
        ("a22", "a2"),
        ("a33", "a3"),
        ("a44", "a4"),
        ("a55", "a5"),
        ("a66", "a6"),
        ("e66", "e6"),
        ("o66", "o6"),
        ("o77", "o7"),
        ("u77", "u7"),
        ("a88", "a8"),
        ("d99", "d9"),
        ("uo77", "uo7"),
        ("nguoi727", "nguòi7"),
        ("A11", "A1"),
        ("hoa11", "hoa1"),
    ] {
        assert_eq!(typed(input), want, "input {input}");
    }
}

#[test]
fn a_literal_digit_locks_the_rest_of_the_word() {
    for input in [
        "2026",
        "0123456789",
        "b1",
        "x6",
        "ma0",
        "nam71",
        "nom81",
        "num81",
        "ben71",
        "mi61",
        "bo9",
        "qu7",
        "h2o",
        "mp3",
        "mp4",
    ] {
        assert_eq!(typed(input), input, "input {input}");
    }
    assert_eq!(typed("man113"), "man13");
    assert_eq!(typed("a66a1"), "a6a1");
}

#[test]
fn backspace_then_keep_typing() {
    for (input, want) in [
        ("a<", ""),
        ("ab<", "a"),
        ("a1<", ""),
        ("man1<", "má"),
        ("man1<g", "mág"),
        ("man1<2", "mà"),
        ("man1<1", "ma1"),
        ("nguoi72<", "ngườ"),
        ("nguoi72<1", "ngướ"),
        ("D9uo72ng<<", "Đườ"),
        ("D9uo72ng<<c5", "Được"),
        ("man11<", "man"),
        ("man11<<", "ma"),
        ("man11<<1", "má"),
        ("tie6ng1<<<<oi6", "tôi"),
        ("2026<<<<a1", "á"),
        ("<<<a1", "á"),
    ] {
        assert_eq!(typed(input), want, "input {input}");
    }
}

#[test]
fn backspace_on_any_word_keeps_it_editable() {
    for word in WORDS.split_whitespace() {
        let mut want = word.to_string();
        want.pop();
        // Deleting a letter, then typing a consonant, must only append it.
        let got = typed(&format!("{}<n", vni(word, Style::MarksThenTone)));
        assert!(got.starts_with(&want) || want.is_empty(), "{word}: {got}");
        assert_eq!(
            got.chars().count(),
            want.chars().count() + 1,
            "{word}: {got}"
        );
    }
}

#[test]
fn very_long_words_do_not_break_the_engine() {
    let long = "a".repeat(500);
    assert_eq!(typed(&long), long);
}
