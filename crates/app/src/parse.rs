//! `oriath-gold parse`: item text in, the parsed item as JSON out.

use std::io::Read as _;
use std::path::Path;

use og_core::data::{DataError, GameData};
use og_core::parser::{self, ParseError};

/// More than any item; the parser refuses text this large anyway.
const MAX_INPUT: u64 = 64 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ParseCommandError {
    #[error("cannot read the item text: {0}")]
    Read(#[from] std::io::Error),
    #[error("game data: {0}")]
    Data(#[from] DataError),
    #[error(transparent)]
    Parse(#[from] ParseError),
}

/// Reads the item text from `file`, or stdin without one, and prints the item.
pub fn run(file: Option<&Path>) -> Result<(), ParseCommandError> {
    let text = read_input(file)?;
    println!("{}", to_json(&text)?);
    Ok(())
}

/// Item text from `file`, or stdin without one; at most [`MAX_INPUT`] bytes.
pub fn read_input(file: Option<&Path>) -> std::io::Result<String> {
    let mut text = String::new();
    match file {
        Some(file) => std::fs::File::open(file)?
            .take(MAX_INPUT)
            .read_to_string(&mut text)?,
        None => std::io::stdin().take(MAX_INPUT).read_to_string(&mut text)?,
    };
    Ok(text)
}

fn to_json(text: &str) -> Result<String, ParseCommandError> {
    let data = GameData::embedded()?;
    let item = parser::parse(text, &data, None)?;
    Ok(serde_json::to_string_pretty(&item).expect("an item serializes"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_an_item_as_json() {
        let text = "Item Class: Helmets\nRarity: Normal\nSuperior Divine Crown\n--------\nItem Level: 81\n";
        let json: serde_json::Value = serde_json::from_str(&to_json(text).unwrap()).unwrap();
        assert_eq!(json["rarity"], "Normal");
        assert_eq!(json["category"], "Helmet");
        assert_eq!(json["item_level"], 81);
        assert_eq!(json["base"]["ref_name"], "Divine Crown");
    }

    #[test]
    fn refuses_text_that_is_not_an_item() {
        assert!(matches!(
            to_json("hello"),
            Err(ParseCommandError::Parse(ParseError::NotAnItem))
        ));
    }
}
