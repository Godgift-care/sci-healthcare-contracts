//! Fails when an event declared by any contract breaks the topic convention in
//! `docs/developers/events.md`.
//!
//! The sources are found by walking `contracts/`, so a new contract or a new
//! file is covered without being listed here.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// Every name an indexed field may have, with its type. One role has one name
/// in every contract: the clinic is always `provider`, never `owner`. Add a
/// name here, and to the docs, only for something no existing name covers.
const TOPIC_FIELDS: &[(&str, &str)] = &[
    ("admin", "Address"),
    ("attester", "Address"),
    ("beneficiary_ref", "BytesN<32>"),
    ("code", "u32"),
    ("funder", "Address"),
    ("new_provider", "Address"),
    ("original_voucher_id", "u64"),
    ("provider", "Address"),
    ("sponsor", "Address"),
    ("to", "Address"),
    ("verifier", "Address"),
];

/// Contract-wide events with nothing to index. Giving one of these a topic
/// now would break the indexers that already read it from the data map.
const WITHOUT_TOPICS: &[&str] = &[
    "AdminChanged",
    "DripChanged",
    "Initialized",
    "MinterChanged",
    "Upgraded",
];

const DOCS: &str = include_str!("../../../docs/developers/events.md");

#[derive(Debug, PartialEq)]
struct Field {
    name: String,
    ty: String,
    topic: bool,
}

#[derive(Debug, PartialEq)]
struct Declared {
    name: String,
    attribute: String,
    fields: Vec<Field>,
}

fn declared_events(source: &str) -> Vec<Declared> {
    let mut events = Vec::new();
    let mut lines = source.lines().map(str::trim);
    while let Some(line) = lines.next() {
        if !line.starts_with("#[contractevent") {
            continue;
        }
        let name = lines
            .by_ref()
            .find_map(|l| l.strip_prefix("pub struct "))
            .expect("#[contractevent] is followed by a public struct")
            .trim_end_matches([' ', '{'])
            .to_string();
        let mut fields = Vec::new();
        let mut topic = false;
        for line in lines.by_ref().take_while(|l| *l != "}") {
            if line == "#[topic]" {
                topic = true;
            } else if let Some((name, ty)) = line
                .strip_prefix("pub ")
                .and_then(|field| field.split_once(": "))
            {
                fields.push(Field {
                    name: name.to_string(),
                    ty: ty.trim_end_matches(',').to_string(),
                    topic,
                });
                topic = false;
            }
        }
        events.push(Declared {
            name,
            attribute: line.to_string(),
            fields,
        });
    }
    events
}

/// What is wrong with one event, one line per problem.
fn deviations(event: &Declared) -> Vec<String> {
    let mut problems = Vec::new();
    let name = &event.name;
    if event.attribute != "#[contractevent]" {
        problems.push(format!(
            "{name}: `{}` overrides the default layout; use plain `#[contractevent]`",
            event.attribute
        ));
    }
    let topics = event.fields.iter().filter(|f| f.topic).count();
    if topics == 0 && !WITHOUT_TOPICS.contains(&name.as_str()) {
        problems.push(format!("{name}: indexes nothing"));
    }
    if topics > 0 && WITHOUT_TOPICS.contains(&name.as_str()) {
        problems.push(format!("{name}: listed in WITHOUT_TOPICS but has topics"));
    }
    if topics > 3 {
        problems.push(format!("{name}: {topics} indexed fields, at most 3"));
    }
    if event.fields.iter().skip(topics).any(|f| f.topic) {
        problems.push(format!("{name}: a #[topic] field follows a data field"));
    }
    for field in event.fields.iter().filter(|f| f.topic) {
        if !TOPIC_FIELDS.contains(&(field.name.as_str(), field.ty.as_str())) {
            problems.push(format!(
                "{name}: topic `{}: {}` is not in the shared vocabulary",
                field.name, field.ty
            ));
        }
    }
    problems
}

/// Every non-test source file of every contract, with its path.
fn sources() -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if path.is_dir() {
                if name != "test" {
                    walk(&path, found);
                }
            } else if name.ends_with(".rs") && !name.ends_with("test.rs") {
                found.push(path);
            }
        }
    }
    let contracts = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut found = Vec::new();
    for entry in fs::read_dir(contracts).unwrap() {
        let src = entry.unwrap().path().join("src");
        if src.is_dir() {
            walk(&src, &mut found);
        }
    }
    found.sort();
    found
        .into_iter()
        .map(|path| {
            let source = fs::read_to_string(&path).unwrap();
            (path, source)
        })
        .collect()
}

#[test]
fn every_event_follows_the_topic_convention() {
    let mut problems = Vec::new();
    let mut seen: BTreeMap<String, Vec<Field>> = BTreeMap::new();
    for (path, source) in sources() {
        for event in declared_events(&source) {
            for problem in deviations(&event) {
                problems.push(format!("{}: {problem}", path.display()));
            }
            // One event name means one layout, whichever contract emits it.
            let first = seen.get(&event.name);
            if first.is_some_and(|fields| *fields != event.fields) {
                problems.push(format!(
                    "{}: {} differs from another contract's event of that name",
                    path.display(),
                    event.name
                ));
            }
            seen.entry(event.name).or_insert(event.fields);
        }
    }
    assert!(seen.len() > 40, "only found {} events", seen.len());
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_event_is_published_through_the_shared_helper() {
    for (path, source) in sources() {
        if path.ends_with("common-events/src/lib.rs") {
            continue;
        }
        for (index, line) in source.lines().enumerate() {
            assert!(
                !line.contains(".publish(") && !line.contains(".publish_event("),
                "{}:{}: publish with `sci_common_events::emit!`",
                path.display(),
                index + 1
            );
        }
    }
}

#[test]
fn the_docs_list_the_whole_vocabulary() {
    for (name, ty) in TOPIC_FIELDS {
        let row = format!("| `{name}` | `{ty}` |");
        assert!(DOCS.contains(&row), "events.md is missing `{row}`");
    }
}

#[test]
fn deviations_are_flagged() {
    let flagged = |source: &str| {
        let events = declared_events(source);
        assert_eq!(events.len(), 1);
        deviations(&events[0]).join("\n")
    };
    let ok = "#[contractevent]\npub struct A {\n#[topic]\npub provider: Address,\npub n: u32,\n}";
    assert_eq!(flagged(ok), "");

    assert!(flagged(&ok.replace("provider", "owner")).contains("vocabulary"));
    assert!(flagged(&ok.replace("Address", "String")).contains("vocabulary"));
    assert!(flagged(&ok.replace("#[topic]\n", "")).contains("indexes nothing"));
    assert!(
        flagged(&ok.replace("contractevent", "contractevent(topics = [\"x\"])"))
            .contains("overrides the default layout")
    );
    assert!(flagged(
        "#[contractevent]\npub struct A {\npub n: u32,\n#[topic]\npub provider: Address,\n}"
    )
    .contains("follows a data field"));
    let four = "#[topic]\npub admin: Address,\n".repeat(4);
    assert!(flagged(&format!("#[contractevent]\npub struct A {{\n{four}}}")).contains("at most 3"));
}
