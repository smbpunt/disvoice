//! Names of the messages, read in the source of their enumerations: what the
//! tests compare the vocabularies with.

/// Variants of this enumeration: the ones with a `type`, and how many pass
/// the reading on to another enumeration.
pub(crate) fn variants(name: &str, source: &str) -> (Vec<String>, usize) {
    let (_, body) = source.split_once(&format!("pub enum {name} {{\n")).unwrap();
    let (body, _) = body.split_once("\n}\n").unwrap();
    let (mut types, mut others, mut untagged) = (Vec::new(), 0, false);
    for line in body.lines() {
        let variant = line
            .strip_prefix("    ")
            .filter(|line| line.starts_with(|first: char| first.is_ascii_uppercase()));
        let Some(variant) = variant else {
            assert!(!line.contains("rename = "), "{name}: {line}");
            untagged |= line.trim() == "#[serde(untagged)]";
            continue;
        };
        let variant = variant.split(|c: char| !c.is_alphanumeric()).next();
        if std::mem::take(&mut untagged) {
            others += 1;
        } else {
            types.push(snake_case(variant.unwrap()));
        }
    }
    (types, others)
}

fn snake_case(name: &str) -> String {
    let mut snake = String::new();
    for letter in name.chars() {
        if letter.is_ascii_uppercase() && !snake.is_empty() {
            snake.push('_');
        }
        snake.push(letter.to_ascii_lowercase());
    }
    snake
}
