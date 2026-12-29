use he_ime::*;

fn d() -> Dictionary {
    Dictionary::from_tsv(include_str!("../data/demo.tsv"), Rules::default())
}

#[test]
fn hints() {
    let d = d();
    assert_eq!(
        d.hint("的", "de"),
        Some(Hint {
            text: "d$".into(),
            red: true
        })
    );
    assert_eq!(d.hint("得", "de").unwrap().text, "ic");
}

#[test]
fn complete_shape() {
    let d = Dictionary::from_tsv(
        "得\tdeic\n德\tdeix\n的\td\n",
        Rules {
            completion: false,
            ..Rules::default()
        },
    );
    assert_eq!(
        d.hint("得", "de"),
        Some(Hint {
            text: "ic".into(),
            red: false
        })
    );
    assert_eq!(
        d.hint("德", "de"),
        Some(Hint {
            text: "ix".into(),
            red: false
        })
    );
}

#[test]
fn selection() {
    let d = d();
    let mut s = Session::default();
    s.key(&d, 'd');
    s.key(&d, ' ');
    assert_eq!(s.output, "的");
    s.toggle();
    s.key(&d, 'x');
    assert_eq!(s.output, "的x");
}

#[test]
fn chinese_punctuation_before_and_after_a_candidate() {
    let d = d();
    let mut s = Session::default();
    for c in "[d,.!?]\\<>".chars() {
        s.key(&d, c);
    }
    assert_eq!(s.output, "【的，。！？】、《》");
    s.toggle();
    s.key(&d, ',');
    assert!(s.output.ends_with(','));
}

#[test]
fn chinese_mode_keeps_technical_symbols_half_width() {
    let d = d();
    let mut s = Session::default();
    let symbols = "/+=-*@#%&~`|";
    for c in symbols.chars() {
        s.key(&d, c);
    }
    assert_eq!(s.output, symbols);
    for c in "d+".chars() {
        s.key(&d, c);
    }
    assert_eq!(s.output, format!("{symbols}的+"));
}

#[test]
fn chinese_punctuation_quotes_and_long_marks() {
    let d = d();
    let mut s = Session::default();
    for c in "\"'()'\"^_$:{}".chars() {
        s.key(&d, c);
    }
    assert_eq!(s.output, "“‘（）’”……——￥：『』");
    s.toggle();
    for c in "\"'^_$:{}".chars() {
        s.key(&d, c);
    }
    assert!(s.output.ends_with("\"'^_$:{}"));
}

#[test]
fn ties() {
    let d = Dictionary::from_tsv(
        "甲\taa\n甲\tab\n",
        Rules {
            completion: false,
            ..Rules::default()
        },
    );
    assert_eq!(d.hint("甲", "ab").unwrap().text, "$");
}

#[test]
fn candidate_filtering_by_code_length() {
    let d = Dictionary::from_tsv(
        "的\td\n地\td\n低\td\n第二步\tdebu\n的\tdebu\n得\tdeic\n德\tdeix\n知道\tvd\n知道\tvidc\n",
        Rules::default(),
    );

    // 1 letter: only the space and ; options (max 2 exact matches, no completions)
    assert_eq!(d.menu("d"), vec!["的", "地"]);
    assert!(d.menu("v").is_empty());

    // 2 letters: single characters + 2-key special words, no 3/4-key multi-char words
    assert_eq!(d.menu("de"), vec!["的", "得", "德"]);
    assert_eq!(d.menu("vd"), vec!["知道"]);
    assert!(d.menu("vi").is_empty());

    // >2 letters: both single characters and multi-char words
    assert_eq!(d.menu("deb"), vec!["第二步", "的"]);
    assert_eq!(d.menu("vid"), vec!["知道"]);
}

#[test]
fn unique_full_code_beats_space_when_a_shorter_code_ties() {
    let dict = Dictionary::from_tsv("层\tcgu\n层\tcgus\n", Rules::default());
    assert_eq!(dict.hint("层", "cgu").unwrap().text, "s");
}

#[test]
fn candidate_pages_stay_in_bounds_and_select_from_the_current_page() {
    let d = Dictionary::from_tsv(
        "甲\taa\n乙\taa\n丙\taa\n丁\taa\n戊\taa\n己\taa\n",
        Rules::default(),
    );
    let mut session = Session::default();
    session.key(&d, 'a');
    session.key(&d, 'a');
    assert_eq!(session.page_count(&d), 2);
    assert!(!session.turn_page(&d, false));
    assert!(session.turn_page(&d, true));
    assert!(!session.turn_page(&d, true));
    assert_eq!(session.code, "aa");
    assert!(session.output.is_empty());
    assert_eq!(session.candidates(&d)[0].text, "己");
    session.key(&d, '[');
    assert_eq!(session.candidates(&d)[0].text, "甲");
    session.key(&d, ']');
    assert!(session.select(&d, 0));
    assert_eq!(session.output, "己");
    assert_eq!(session.page, 0);
}

#[test]
fn shape_hints_use_unicode_and_only_annotate_single_characters() {
    let dict = Dictionary::from_tsv("清\tqk\n清楚\tqk\n★\tqk\n", Rules::default());
    let session = Session {
        code: "qk".into(),
        ..Session::default()
    };
    let candidates = session.candidates(&dict);
    assert_eq!(candidates[0].shape_hint, Some("氵(d)＋月(o)"));
    assert!(candidates[0].hint.is_some());
    assert_eq!(candidates[1].shape_hint, None);
    assert_eq!(candidates[2].shape_hint, None);
}

