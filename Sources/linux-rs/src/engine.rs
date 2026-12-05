//! VNI composer. The engine keeps the raw keys of the current word, recomposes
//! the whole word after every key and diffs it against what is on screen.

/// What the daemon has to do on screen: erase `backspaces` chars, then type `text`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Edit {
    pub backspaces: usize,
    pub text: String,
}

/// Longest word we keep composing; anything longer is not Vietnamese.
const MAX_KEYS: usize = 64;

type Keys = Vec<(char, bool)>;

#[derive(Default)]
pub struct Engine {
    keys: Keys,
    shown: String,
    history: Vec<(Keys, String)>,
}

impl Engine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds a lowercase ASCII letter or digit.
    pub fn key(&mut self, c: char, upper: bool) -> Edit {
        if self.keys.len() >= MAX_KEYS {
            self.reset();
        }
        self.history.push((self.keys.clone(), self.shown.clone()));
        self.keys.push((c, upper));
        let next = compose(&self.keys);
        let edit = diff(&self.shown, &next);
        self.shown = next;
        edit
    }

    /// The real Backspace was forwarded: continue from the word that shows one
    /// char less. Prefers the keys actually typed, else derives equivalent ones.
    pub fn backspace(&mut self) {
        let mut target = self.shown.clone();
        target.pop();
        if target.is_empty() {
            return self.reset();
        }
        if let Some(i) = self.history.iter().rposition(|(_, s)| *s == target) {
            self.keys = self.history[i].0.clone();
            self.history.truncate(i);
        } else if let Some(keys) = keys_for(&target) {
            self.keys = keys;
            self.history.clear();
        } else {
            return self.reset();
        }
        self.shown = target;
    }

    /// Word break.
    pub fn reset(&mut self) {
        self.keys.clear();
        self.shown.clear();
        self.history.clear();
    }
}

/// VNI keys that compose to `word`: the letters, then the marks, then the tone.
fn keys_for(word: &str) -> Option<Keys> {
    const MARKS: [(Mark, char); 4] = [
        (Mark::Circumflex, '6'),
        (Mark::Horn, '7'),
        (Mark::Breve, '8'),
        (Mark::Stroke, '9'),
    ];
    let mut keys = Keys::new();
    let mut marks: Vec<char> = Vec::new();
    let mut tone = None;
    for ch in word.chars() {
        let lower = ch.to_lowercase().next()?;
        let (base, mark, t) = if lower == 'đ' {
            ('d', Mark::Stroke, 0)
        } else {
            VOWELS
                .iter()
                .find_map(|&(c, m, f)| f.chars().position(|x| x == lower).map(|t| (c, m, t)))
                .unwrap_or((lower, Mark::None, 0))
        };
        keys.push((base, ch != lower));
        if let Some(&(_, digit)) = MARKS.iter().find(|(m, _)| *m == mark) {
            // A single 7 covers "ươ".
            if !(digit == '7' && marks.last() == Some(&'7')) {
                marks.push(digit);
            }
        }
        if t != 0 {
            tone = char::from_digit(t as u32, 10);
        }
    }
    keys.extend(marks.into_iter().chain(tone).map(|d| (d, false)));
    (compose(&keys) == word).then_some(keys)
}

fn diff(old: &str, new: &str) -> Edit {
    let common = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    Edit {
        backspaces: old.chars().count() - common,
        text: new.chars().skip(common).collect(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    None,
    Circumflex,
    Horn,
    Breve,
    Stroke,
}

struct Letter {
    c: char,
    upper: bool,
    mark: Mark,
}

fn is_vowel(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y')
}

fn compose(keys: &[(char, bool)]) -> String {
    let mut word: Vec<Letter> = Vec::new();
    // 0 = no tone, 1..=5 = sắc, huyền, hỏi, ngã, nặng
    let mut tone = 0usize;
    // Once a digit shows up literally, everything after it is literal too.
    let mut locked = false;

    for &(c, upper) in keys {
        if !c.is_ascii_digit() || locked {
            word.push(Letter {
                c,
                upper,
                mark: Mark::None,
            });
            continue;
        }
        let consumed = match c {
            '1'..='5' => {
                let t = c as usize - '0' as usize;
                if !word.iter().any(|l| is_vowel(l.c)) {
                    false
                } else if tone == t {
                    tone = 0;
                    false
                } else {
                    tone = t;
                    true
                }
            }
            '0' => std::mem::replace(&mut tone, 0) != 0,
            '6' => apply_mark(&mut word, &['a', 'e', 'o'], Mark::Circumflex),
            '7' => apply_horn(&mut word),
            '8' => apply_mark(&mut word, &['a'], Mark::Breve),
            '9' => apply_mark(&mut word, &['d'], Mark::Stroke),
            _ => false,
        };
        if !consumed {
            word.push(Letter {
                c,
                upper: false,
                mark: Mark::None,
            });
            locked = true;
        }
    }

    settle_uo(&mut word);
    render(&word, tone)
}

/// How a horned "uo" ends up depends on what follows it.
fn settle_uo(word: &mut [Letter]) {
    for i in 0..word.len().saturating_sub(1) {
        if word[i].c != 'u' || word[i + 1].c != 'o' || after_q(word, i) {
            continue;
        }
        let next = word.get(i + 2).map(|l| l.c);
        let horns = (word[i].mark == Mark::Horn, word[i + 1].mark == Mark::Horn);
        let after_th = i >= 2 && word[i - 2].c == 't' && word[i - 1].c == 'h';
        if horns == (true, true) && after_th && !next.is_some_and(|c| c.is_ascii_alphabetic()) {
            // thuở
            word[i].mark = Mark::None;
        } else if horns.0 != horns.1 && next.is_some_and(|c| "ncimpt".contains(c)) {
            // thương
            word[i].mark = Mark::Horn;
            word[i + 1].mark = Mark::Horn;
        }
    }
}

/// Puts `mark` on the last letter among `targets`. Returns false when the digit
/// has to appear literally: nothing to mark, or a repeat that removes the mark.
fn apply_mark(word: &mut [Letter], targets: &[char], mark: Mark) -> bool {
    match word.iter_mut().rev().find(|l| targets.contains(&l.c)) {
        Some(l) if l.mark == mark => {
            l.mark = Mark::None;
            false
        }
        Some(l) => {
            l.mark = mark;
            true
        }
        None => false,
    }
}

fn after_q(word: &[Letter], i: usize) -> bool {
    word[i].c == 'u' && i > 0 && word[i - 1].c == 'q'
}

fn apply_horn(word: &mut [Letter]) -> bool {
    let pair = (0..word.len().saturating_sub(1))
        .rev()
        .find(|&i| word[i].c == 'u' && matches!(word[i + 1].c, 'o' | 'u') && !after_q(word, i));
    let targets = match pair {
        // uo -> ươ (người, rượu)
        Some(i) if word[i + 1].c == 'o' => vec![i, i + 1],
        // uu -> ưu (lưu, cứu)
        Some(i) => vec![i],
        None => (0..word.len())
            .rev()
            .find(|&i| matches!(word[i].c, 'o' | 'u') && !after_q(word, i))
            .into_iter()
            .collect(),
    };
    if targets.is_empty() {
        return false;
    }
    let repeat = targets.iter().all(|&i| word[i].mark == Mark::Horn);
    for i in targets {
        word[i].mark = if repeat { Mark::None } else { Mark::Horn };
    }
    !repeat
}

/// Index of the letter that carries the tone (modern orthography).
fn tone_position(word: &[Letter]) -> Option<usize> {
    let end = word.iter().rposition(|l| is_vowel(l.c))? + 1;
    let mut start = end - 1;
    while start > 0 && is_vowel(word[start - 1].c) {
        start -= 1;
    }
    // The u of "qu" and the i of "gi" belong to the consonant.
    if end - start > 1 && start > 0 {
        let pair = (word[start - 1].c, word[start].c);
        if pair == ('q', 'u') || pair == ('g', 'i') {
            start += 1;
        }
    }
    if let Some(i) = (start..end).rev().find(|&i| word[i].mark != Mark::None) {
        return Some(i);
    }
    Some(match end - start {
        1 => start,
        2 => {
            let closed = word[end..].iter().any(|l| l.c.is_ascii_alphabetic());
            let glide = matches!(
                (word[start].c, word[start + 1].c),
                ('o', 'a') | ('o', 'e') | ('u', 'y')
            );
            if closed || glide {
                start + 1
            } else {
                start
            }
        }
        _ => start + 1,
    })
}

/// Every vowel with its six tone forms: plain, sắc, huyền, hỏi, ngã, nặng.
const VOWELS: [(char, Mark, &str); 12] = [
    ('a', Mark::None, "aáàảãạ"),
    ('a', Mark::Breve, "ăắằẳẵặ"),
    ('a', Mark::Circumflex, "âấầẩẫậ"),
    ('e', Mark::None, "eéèẻẽẹ"),
    ('e', Mark::Circumflex, "êếềểễệ"),
    ('i', Mark::None, "iíìỉĩị"),
    ('o', Mark::None, "oóòỏõọ"),
    ('o', Mark::Circumflex, "ôốồổỗộ"),
    ('o', Mark::Horn, "ơớờởỡợ"),
    ('u', Mark::None, "uúùủũụ"),
    ('u', Mark::Horn, "ưứừửữự"),
    ('y', Mark::None, "yýỳỷỹỵ"),
];

fn forms(c: char, mark: Mark) -> Option<&'static str> {
    VOWELS
        .iter()
        .find(|&&(v, m, _)| v == c && m == mark)
        .map(|&(_, _, f)| f)
}

fn render(word: &[Letter], tone: usize) -> String {
    let toned = if tone == 0 { None } else { tone_position(word) };
    word.iter()
        .enumerate()
        .map(|(i, l)| {
            let t = if toned == Some(i) { tone } else { 0 };
            let ch = match forms(l.c, l.mark) {
                Some(f) => f.chars().nth(t).unwrap_or(l.c),
                None if l.mark == Mark::Stroke => 'đ',
                None => l.c,
            };
            if l.upper {
                ch.to_uppercase().next().unwrap_or(ch)
            } else {
                ch
            }
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Types `input` the way an application would see it.
    pub(crate) fn typed(input: &str) -> String {
        let mut engine = Engine::new();
        let mut screen = String::new();
        for c in input.chars() {
            if c == '<' {
                screen.pop();
                engine.backspace();
                continue;
            }
            let edit = engine.key(c.to_ascii_lowercase(), c.is_ascii_uppercase());
            for _ in 0..edit.backspaces {
                screen.pop();
            }
            screen.push_str(&edit.text);
        }
        screen
    }

    fn check(cases: &[(&str, &str)]) {
        for (input, want) in cases {
            assert_eq!(typed(input), *want, "input {input}");
        }
    }

    #[test]
    fn modern_tone_placement() {
        check(&[
            ("hoa1", "hoá"),
            ("mua1", "múa"),
            ("qua1", "quá"),
            ("gia2", "già"),
            ("gi2", "gì"),
            ("thuy3", "thuỷ"),
            ("khoe3", "khoẻ"),
            ("tuye6n2", "tuyền"),
            ("nguoi72", "người"),
            ("oai1", "oái"),
            ("khuya1", "khuýa"),
            ("oan1", "oán"),
            ("chao2", "chào"),
            ("beo1", "béo"),
        ]);
    }

    #[test]
    fn marks() {
        check(&[
            ("mua71", "mứa"),
            ("ruou75", "rượu"),
            ("luu7", "lưu"),
            ("quo7", "quơ"),
            ("thuo73", "thuở"),
            ("thuo7ng", "thương"),
            ("thuo72ng", "thường"),
            ("u7on", "ươn"),
            ("nam8", "năm"),
            ("D9i1u", "Đíu"),
            ("Diu91", "Đíu"),
            ("D9UO72NG", "ĐƯỜNG"),
            ("MinhBeo1", "MinhBéo"),
            ("MinhBe1o", "MinhBéo"),
            ("ma10", "ma"),
            ("ma12", "mà"),
        ]);
    }

    #[test]
    fn literal_digits_lock_the_word() {
        check(&[
            ("man11", "man1"),
            ("man113", "man13"),
            ("nam71", "nam71"),
            ("nom81", "nom81"),
            ("a66", "a6"),
            ("uo77", "uo7"),
            ("d99", "d9"),
            ("ma0", "ma0"),
            ("2026", "2026"),
        ]);
    }

    #[test]
    fn backspace() {
        check(&[
            ("hoa1<", "ho"),
            ("hoa1<a2", "hoà"),
            ("man11<3", "mản"),
            ("a1<a1", "á"),
        ]);
    }

    #[test]
    fn edit_is_minimal() {
        let mut engine = Engine::new();
        engine.key('m', false);
        engine.key('a', false);
        engine.key('n', false);
        assert_eq!(
            engine.key('1', false),
            Edit {
                backspaces: 2,
                text: "án".into()
            }
        );
    }
}
