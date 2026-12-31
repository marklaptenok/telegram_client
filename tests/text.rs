use telegram_client::{Command, MAX_MESSAGE_LENGTH, deep_link, split};

#[test]
fn a_short_text_is_one_message() {
    assert_eq!(split("Hello.", MAX_MESSAGE_LENGTH), ["Hello."]);
    assert!(split("", MAX_MESSAGE_LENGTH).is_empty());
}

#[test]
fn a_long_text_is_cut_at_line_ends_within_the_limit() {
    let text = "first line\nsecond line\nthird line";
    assert_eq!(split(text, 23), ["first line\nsecond line", "third line"]);
    let pieces = split(text, 12);
    assert_eq!(pieces, ["first line", "second line", "third line"]);
}

#[test]
fn a_long_line_is_cut_at_spaces_then_anywhere() {
    assert_eq!(split("one two three", 8), ["one two", "three"]);
    assert_eq!(split("abcdefghij", 4), ["abcd", "efgh", "ij"]);
}

#[test]
fn the_limit_counts_characters_not_bytes() {
    let russian = "ё".repeat(4096);
    let whole = split(&russian, MAX_MESSAGE_LENGTH);
    assert_eq!((whole.len(), whole.concat()), (1, russian));
    let longer = "ё".repeat(4097);
    let pieces = split(&longer, MAX_MESSAGE_LENGTH);
    assert_eq!(pieces.len(), 2);
    assert_eq!(pieces[0].chars().count(), 4096);
    assert_eq!(pieces.concat(), longer);
}

#[test]
fn every_piece_fits_and_nothing_is_lost_but_cut_spaces() {
    let text: String = (0..3000).map(|n| format!("word{n} ")).collect();
    let pieces = split(&text, 100);
    assert!(
        pieces
            .iter()
            .all(|piece| piece.chars().count() <= 100 && !piece.is_empty())
    );
    assert_eq!(pieces.join(" ").split_whitespace().count(), 3000);
}

#[test]
fn a_deep_link_carries_its_start_parameter() {
    assert_eq!(
        deep_link("collaboartive_bot", "abc_DEF-123").as_deref(),
        Some("https://t.me/collaboartive_bot?start=abc_DEF-123")
    );
    assert_eq!(
        deep_link("collaboartive_bot", &"a".repeat(64)).map(|link| link.len()),
        Some(101)
    );
}

#[test]
fn a_start_parameter_telegram_would_refuse_makes_no_link() {
    for parameter in ["", "has space", "slash/", "plus+", "ё", &"a".repeat(65)] {
        assert_eq!(
            deep_link("collaboartive_bot", parameter),
            None,
            "{parameter:?}"
        );
    }
    assert_eq!(deep_link("", "abc"), None);
}

#[test]
fn commands_are_read_with_or_without_the_slash_and_the_bot_name() {
    assert_eq!(
        Command::parse("/start abc"),
        Some(Command {
            name: "start".to_owned(),
            arguments: vec!["abc".to_owned()]
        })
    );
    assert_eq!(
        Command::parse("/Log@health_bot 5"),
        Some(Command {
            name: "log".to_owned(),
            arguments: vec!["5".to_owned()]
        })
    );
    assert_eq!(
        Command::parse("log  5   6"),
        Some(Command {
            name: "log".to_owned(),
            arguments: vec!["5".to_owned(), "6".to_owned()]
        })
    );
    assert_eq!(Command::parse("   "), None);
    assert_eq!(Command::parse("/"), None);
}
