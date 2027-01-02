//! Bounds of the types added by version 13: the theme of the server.

use serde_json::{Value, json};

use crate::*;

/// Read, and holding nothing unknown to this version (F622).
fn accepts<T: serde::de::DeserializeOwned + serde::Serialize>(value: Value) -> bool {
    serde_json::from_value::<T>(value).is_ok_and(|read| only_known(read).is_ok())
}

#[test]
fn a_theme_id_is_32_hexadecimal_characters() {
    let id = ThemeId::from_bytes([0xab; THEME_ID_BYTES]);
    let text = "ab".repeat(16);
    assert_eq!(id.to_hex(), text);
    assert_eq!(id.to_string(), text);
    assert_eq!(format!("{id:?}"), format!("ThemeId({text})"));
    assert_eq!(id.as_bytes(), &[0xab; 16]);
    assert_eq!(serde_json::to_value(id).unwrap(), json!(text));
    assert_eq!(serde_json::from_value::<ThemeId>(json!(text)).unwrap(), id);
    assert_eq!(ThemeId::from_hex(&text), Ok(id));
    // An uppercase form names the same theme, written back in lowercase.
    let uppercase = ThemeId::from_hex(&text.to_uppercase()).unwrap();
    assert_eq!(uppercase.to_hex(), text);
}

#[test]
fn malformed_theme_ids_are_refused() {
    for wrong in [
        String::new(),
        "a".repeat(31),
        "a".repeat(33),
        "a".repeat(30),
        "a".repeat(34),
        "a".repeat(64),
        format!("{}g", "a".repeat(31)),
        format!("{} ", "a".repeat(31)),
        format!(" {} ", "a".repeat(32)),
        format!("{}\n", "a".repeat(32)),
        "../../../../../../../../etc/pass".to_owned(),
        // 32 bytes, 16 characters.
        "é".repeat(16),
    ] {
        assert!(ThemeId::from_hex(&wrong).is_err(), "{wrong:?}");
        assert!(!accepts::<ThemeId>(json!(wrong)), "{wrong:?}");
    }
    assert!(!accepts::<ThemeId>(json!(12)));
    assert!(!accepts::<ThemeId>(Value::Null));
}

/// F499: 0, max, max + 1, at construction and at reading.
#[test]
fn theme_values_are_bounded() {
    for (length, accepted) in [
        (0, false),
        (1, true),
        (MAX_THEME_BYTES, true),
        (MAX_THEME_BYTES + 1, false),
    ] {
        let text = "a".repeat(length);
        assert_eq!(
            ThemeValues::new(text.as_str()).is_ok(),
            accepted,
            "{length}"
        );
        assert_eq!(accepts::<ThemeValues>(json!(text)), accepted, "{length}");
    }
    assert_eq!(
        ThemeValues::new("a".repeat(16_385)).unwrap_err(),
        ValidationError::OutOfRange {
            field: "values",
            min: 1,
            max: 16_384,
            actual: 16_385,
        }
    );
}

/// The bound is in bytes: 4,096 characters of four bytes are accepted, one
/// more is refused although it is far from 16,384 characters.
#[test]
fn theme_values_are_counted_in_bytes() {
    let full = "😀".repeat(MAX_THEME_BYTES / 4);
    assert!(ThemeValues::new(full.as_str()).is_ok());
    let beyond = format!("{full}é");
    assert!(ThemeValues::new(beyond.as_str()).is_err());
    assert!(!accepts::<ThemeValues>(json!(beyond)));
}

#[test]
fn control_characters_are_refused_but_for_lines_and_tabs() {
    let allowed = "format = 1\r\n\tname = \"é\"\n";
    let values = ThemeValues::new(allowed).unwrap();
    assert_eq!(values.as_str(), allowed);
    assert_eq!(serde_json::to_value(&values).unwrap(), json!(allowed));
    assert_eq!(values.into_inner(), allowed);
    for c in ('\0'..='\u{9f}').filter(|c| c.is_control() && !"\n\r\t".contains(*c)) {
        for text in [format!("{c}a"), format!("a{c}"), format!("a{c}a")] {
            assert_eq!(
                ThemeValues::new(text.as_str()).unwrap_err(),
                ValidationError::ControlCharacter { field: "values" },
                "{c:?}"
            );
            assert!(!accepts::<ThemeValues>(json!(text)), "{c:?}");
        }
    }
    assert!(!accepts::<ThemeValues>(json!(1)));
    assert!(!accepts::<ThemeValues>(Value::Null));
}

/// The file of an admin has no place in a log.
#[test]
fn the_debug_form_hides_the_values() {
    let values = ThemeValues::new("name = \"secret\"").unwrap();
    assert_eq!(format!("{values:?}"), "ThemeValues(15 bytes)");
}

/// F502: 0, max, max + 1.
#[test]
fn a_background_is_bounded() {
    for (bytes, accepted) in [
        (0, false),
        (1, true),
        (1_048_576, true),
        (1_048_577, false),
        (u64::MAX, false),
    ] {
        assert_eq!(BackgroundSize::new(bytes).is_ok(), accepted, "{bytes}");
        assert_eq!(accepts::<BackgroundSize>(json!(bytes)), accepted, "{bytes}");
    }
    for (side, accepted) in [(0, false), (1, true), (2_560, true), (2_561, false)] {
        assert_eq!(BackgroundPixels::new(side).is_ok(), accepted, "{side}");
        assert_eq!(accepts::<BackgroundPixels>(json!(side)), accepted, "{side}");
    }
}

/// X8: the surface of a 2,560 x 1,440 image, whatever its shape.
#[test]
fn the_surface_of_a_background_is_bounded() {
    for (width, height, accepted) in [
        (2_560, 1_440, true),
        (1_440, 2_560, true),
        (1_920, 1_920, true),
        // The smallest surface above the bound that two sides can make.
        (1_793, 2_056, false),
        (2_560, 1_441, false),
        (1_921, 1_920, false),
        (2_560, 2_560, false),
        (0, 1, false),
        (1, 2_561, false),
    ] {
        let built = BackgroundDimensions::new(width, height);
        assert_eq!(built.is_ok(), accepted, "{width} x {height}");
        let read = json!({"width": width, "height": height});
        assert_eq!(
            accepts::<BackgroundDimensions>(read),
            accepted,
            "{width} x {height}"
        );
    }
    assert_eq!(
        BackgroundDimensions::new(2_560, 1_441).unwrap_err(),
        ValidationError::OutOfRange {
            field: "background_area",
            min: 1,
            max: 3_686_400,
            actual: 3_688_960,
        }
    );
    let sides = BackgroundDimensions::new(640, 360).unwrap();
    assert_eq!((sides.width().get(), sides.height().get()), (640, 360));
}

#[test]
fn a_background_is_a_png_or_a_jpeg() {
    for (word, format) in [
        ("png", Some(BackgroundFormat::Png)),
        ("jpeg", Some(BackgroundFormat::Jpeg)),
        ("webp", None),
        ("gif", None),
    ] {
        let read = serde_json::from_value::<BackgroundFormat>(json!(word)).ok();
        assert_eq!(read, format, "{word}");
        let image: ImageFormat = serde_json::from_value(json!(word)).unwrap();
        assert_eq!(BackgroundFormat::try_from(image).ok(), format, "{word}");
        if let Some(format) = format {
            assert_eq!(ImageFormat::from(format), image);
            assert_eq!(serde_json::to_value(format).unwrap(), json!(word));
        }
    }
    assert!(!accepts::<BackgroundFormat>(json!("PNG")));
}

fn theme_json() -> Value {
    json!({"id": "0a".repeat(16), "values": "format = 1\n",
           "background": {"size": 1_048_576, "format": "jpeg", "width": 2_560, "height": 1_440}})
}

#[test]
fn a_server_theme_has_this_shape() {
    let background = ThemeBackground {
        size: BackgroundSize::new(1_048_576).unwrap(),
        format: BackgroundFormat::Jpeg,
        dimensions: BackgroundDimensions::new(2_560, 1_440).unwrap(),
    };
    let mut theme = ServerTheme {
        id: ThemeId::from_bytes([0x0a; 16]),
        values: ThemeValues::new("format = 1\n").unwrap(),
        background: Some(background),
    };
    let mut expected = theme_json();
    assert_eq!(serde_json::to_value(&theme).unwrap(), expected);
    assert_eq!(
        serde_json::from_value::<ServerTheme>(expected.clone()).unwrap(),
        theme
    );
    theme.background = None;
    expected["background"] = Value::Null;
    assert_eq!(serde_json::to_value(&theme).unwrap(), expected);
    assert_eq!(
        serde_json::from_value::<ServerTheme>(expected).unwrap(),
        theme
    );
}

/// F507: a hostile server cannot make the client hold any of these.
#[test]
fn hostile_server_themes_are_refused() {
    for (pointer, wrong) in [
        ("/id", json!("zz".repeat(16))),
        ("/id", Value::Null),
        ("/values", json!("")),
        ("/values", json!("a\u{0}")),
        ("/values", json!("a".repeat(MAX_THEME_BYTES + 1))),
        ("/values", Value::Null),
        ("/background", json!({})),
        ("/background", json!("fond.png")),
        ("/background/size", json!(0)),
        ("/background/size", json!(MAX_THEME_BACKGROUND_BYTES + 1)),
        ("/background/size", json!(-1)),
        ("/background/format", json!(3)),
        ("/background/width", json!(0)),
        ("/background/width", json!(MAX_THEME_BACKGROUND_PIXELS + 1)),
        ("/background/height", json!(0)),
        ("/background/height", json!(1.5)),
        ("/background/height", json!(MAX_THEME_BACKGROUND_PIXELS + 1)),
        // With a width of 2,560: each side fits, the surface does not.
        ("/background/height", json!(1_441)),
    ] {
        let mut theme = theme_json();
        *theme.pointer_mut(pointer).unwrap() = wrong.clone();
        assert!(!accepts::<ServerTheme>(theme), "{pointer}: {wrong}");
    }
    for field in ["id", "values", "background"] {
        let mut theme = theme_json();
        theme.as_object_mut().unwrap().remove(field);
        assert!(!accepts::<ServerTheme>(theme), "{field} absent");
    }
    for field in ["size", "format", "width", "height"] {
        let mut theme = theme_json();
        let background = theme["background"].as_object_mut().unwrap();
        background.remove(field);
        assert!(!accepts::<ServerTheme>(theme), "{field} absent");
    }
}
