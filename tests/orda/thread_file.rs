use std::fs;

use orda::day::Zone;
use orda::model::message::file::ThreadFile;
use orda::project::{Author, Change, Person, ThreadMessages};
use serde_json::Value;

use crate::support::fixture;

/// The read of the thread 9, `Benoit · double loyalty`: message 18 from Benoit at 12 Nov 2026 10:45 UTC, and message
/// 19 from the user at 13 Nov 2026 13:20 UTC.
fn thread_9() -> ThreadMessages {
    let line = fs::read_to_string(fixture("knowledge/thread-9.jsonl")).unwrap();
    let reply: Value = serde_json::from_str(&line).unwrap();

    serde_json::from_value(reply["value"].clone()).unwrap()
}

/// The persons of the store: Sam and Benoit.
fn persons() -> Vec<Person> {
    [(1, "Sam"), (2, "Benoit")]
        .map(|(id, name)| Person {
            id,
            name: name.to_owned(),
        })
        .to_vec()
}

/// The file of the thread 9 in UTC, with `typed` as its last block.
fn file(typed: Option<(Author, String)>) -> ThreadFile {
    ThreadFile::new(
        9,
        "Benoit · double loyalty",
        &thread_9(),
        &persons(),
        Zone::Fixed(0),
        typed,
    )
}

/// The file of the thread 9 as Orda writes it.
const WRITTEN: &str = "# Benoit · double loyalty

## Benoit · 12 Nov 2026 10:45 <!-- 18 -->

Sales start at J+1 and end at J+35.

## you · 13 Nov 2026 13:20 <!-- 19 -->

Double loyalty points in May?
";

#[test]
fn the_file_has_a_heading_with_the_author_the_time_and_the_id_of_each_message() {
    assert_eq!(file(None).text(), WRITTEN);
    assert_eq!(file(None).changes(WRITTEN), Ok(Vec::new()));
}

#[test]
fn the_text_of_the_field_is_a_last_block_with_its_author_alone_and_is_logged_now() {
    let typed = file(Some((
        Author::Person(2),
        "Yes, in May.\nOnly online.".to_owned(),
    )));
    let text = typed.text();

    assert_eq!(
        text,
        format!("{WRITTEN}\n## Benoit\n\nYes, in May.\nOnly online.\n")
    );
    assert_eq!(
        typed.changes(&text),
        Ok(vec![Change::Log {
            from: Author::Person(2),
            at: None,
            text: "Yes, in May.\nOnly online.".to_owned(),
        }])
    );
}

#[test]
fn a_saved_file_gives_the_edits_then_the_deletes_then_the_logs() {
    // Message 19 moves before 18 with a new text, and 18 goes to the user and to 11:00. Message 19 keeps its time
    // with no time, and a new block of Benoit has a time. The title changed, and a blank new block is nothing.
    let saved = "# another title

## you · 13 Nov 2026 13:20 <!-- 19 -->

Double loyalty points in June?

## Benoit · 12 Nov 2026 11:30

  It starts on 1 June.
second line

## you
";

    assert_eq!(
        file(None).changes(saved),
        Ok(vec![
            Change::Edit {
                message: 19,
                text: "Double loyalty points in June?".to_owned(),
                at: None,
                from: None,
            },
            Change::Delete { message: 18 },
            Change::Log {
                from: Author::Person(2),
                at: Some(1_794_483_000_000),
                text: "  It starts on 1 June.\nsecond line".to_owned(),
            },
        ])
    );

    let moved = "## you · 12 Nov 2026 11:00 <!-- 18 -->

Sales start at J+1 and end at J+35.

## you <!-- 19 -->
Double loyalty points in May?";
    assert_eq!(
        file(None).changes(moved),
        Ok(vec![Change::Edit {
            message: 18,
            text: "Sales start at J+1 and end at J+35.".to_owned(),
            at: Some(1_794_481_200_000),
            from: Some(Author::User),
        }])
    );
}

#[test]
fn a_time_in_the_same_minute_keeps_the_seconds_of_the_message() {
    let mut read = thread_9();
    read.messages[0].at += 42_000;
    let file = ThreadFile::new(9, "t", &read, &persons(), Zone::Fixed(0), None);

    assert_eq!(file.changes(&file.text()), Ok(Vec::new()));
}

#[test]
fn a_block_that_does_not_parse_names_itself_and_gives_no_change() {
    for (saved, error) in [
        (
            "## Sam · 12 Nov 2026 10:45 <!-- 18 -->\n\nhi\n",
            "block \"## Sam · 12 Nov 2026 10:45\": no person Sam in this thread",
        ),
        (
            "## you · 31 Nov 2026 10:45 <!-- 18 -->\n\nhi\n",
            "block \"## you · 31 Nov 2026 10:45\": not a time: 31 Nov 2026 10:45",
        ),
        (
            "## you <!-- 7 -->\n\nhi\n",
            "block \"## you\": no message 7 in this thread",
        ),
        (
            "## you <!-- 19 -->\n\nhi\n## you <!-- 19 -->\n\nho\n",
            "block \"## you\": message 19 twice",
        ),
        (
            "## you <!-- 19 -->\n\n",
            "block \"## you\": no text: remove the block to delete it",
        ),
        (
            "## you 19 -->\n\nhi\n",
            "block \"## you 19 -->\": no <!-- before -->",
        ),
    ] {
        assert_eq!(file(None).changes(saved), Err(error.to_owned()), "{saved}");
    }
}

/// The text of a message with Markdown headings, and a line that starts with `\` and then `## `.
const HEADINGS: &str = "Plan:\n\n## you\n\nmore\n## Steps\n\\## kept\n# title";

#[test]
fn a_heading_in_a_text_is_escaped_and_starts_no_block() {
    let mut read = thread_9();
    read.messages[0].text = HEADINGS.to_owned();
    let file = ThreadFile::new(9, "t", &read, &persons(), Zone::Fixed(0), None);
    let text = file.text();

    assert!(
        text.contains("Plan:\n\n\\## you\n\nmore\n\\## Steps\n\\\\## kept\n# title\n"),
        "{text}"
    );
    assert_eq!(file.changes(&text), Ok(Vec::new()));

    let saved = text.replace("Double loyalty points in May?", "In June?");
    assert_eq!(
        file.changes(&saved),
        Ok(vec![Change::Edit {
            message: 19,
            text: "In June?".to_owned(),
            at: None,
            from: None,
        }])
    );

    let saved = text.replace("more", "less");
    assert_eq!(
        file.changes(&saved),
        Ok(vec![Change::Edit {
            message: 18,
            text: HEADINGS.replace("more", "less"),
            at: None,
            from: None,
        }])
    );
}

#[test]
fn an_escaped_heading_in_a_new_block_is_logged_as_a_heading() {
    let typed = file(Some((Author::User, "## Steps\nfirst".to_owned())));
    let text = typed.text();

    assert!(text.ends_with("\n## you\n\n\\## Steps\nfirst\n"), "{text}");
    assert_eq!(
        typed.changes(&text),
        Ok(vec![Change::Log {
            from: Author::User,
            at: None,
            text: "## Steps\nfirst".to_owned(),
        }])
    );
}
