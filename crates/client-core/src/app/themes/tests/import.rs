//! Import of a theme: the file, its image, what is refused (F499 to F502).

use std::path::Path;

use disvoice_theme::{
    BuiltIn, ImageProblem, MAX_IMAGE_BYTES, MAX_PREPARED_BYTES, MAX_THEME_BYTES, Problem,
    ProblemKind, Rejected, Rgb,
};
use image::metadata::Orientation;
use image::{DynamicImage, RgbImage, Rgba, RgbaImage};

use super::import::{ImportRefusal, PreparedTheme, read_theme};
use super::picture::{self, Opened};
use super::samples::{lying_jpeg, plain_png, theme, write};
use super::source::{Links, read_bounded};
use crate::files::picture::tests::{
    BLUE, GREEN, RED, WHITE, close, decoded, exif_of, gif, jpeg, png, quarters, webp, with_exif,
};

const BACKGROUND: Rgb = Rgb::new(200, 100, 0);

/// Imports a theme whose image is the file `fond.png` of these bytes.
fn with_image(bytes: &[u8]) -> Result<PreparedTheme, ImportRefusal> {
    let dir = tempfile::tempdir().unwrap();
    let file = write(dir.path(), "Nuit", Some("fond.png"));
    std::fs::write(dir.path().join("fond.png"), bytes).unwrap();
    read_theme(&file)
}

fn rejected(outcome: Result<PreparedTheme, ImportRefusal>) -> Rejected {
    match outcome {
        Err(ImportRefusal::Invalid(rejected)) => rejected,
        other => panic!("refused theme expected, got {other:?}"),
    }
}

fn image_problem(outcome: Result<PreparedTheme, ImportRefusal>) -> ImageProblem {
    match rejected(outcome).problems() {
        [
            Problem {
                line: Some(_),
                key,
                kind: ProblemKind::Image(problem),
            },
        ] if key == "backdrop.image.file" => *problem,
        other => panic!("one problem of image expected, got {other:?}"),
    }
}

fn upright(image: DynamicImage) -> Opened {
    Opened {
        image,
        orientation: Orientation::NoTransforms,
    }
}

fn shown(theme: &PreparedTheme) -> RgbImage {
    let frame = theme.picture.as_ref().unwrap().decode().unwrap();
    // BGRA, for the screen.
    RgbImage::from_fn(frame.buffer().width(), frame.buffer().height(), |x, y| {
        let [b, g, r, _] = frame.buffer().get_pixel(x, y).0;
        image::Rgb([r, g, b])
    })
}

/// F499: the theme is that of the file, whatever its extension; it has no
/// image if it names none, even with one beside it.
#[test]
fn a_theme_is_read_as_its_author_wrote_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("fond.png"), "not even an image").unwrap();
    let file = dir.path().join("nuit.txt");
    std::fs::write(&file, theme("Nuit", None)).unwrap();
    let read = read_theme(&file).unwrap();
    assert_eq!(read.name().as_str(), "Nuit");
    assert_eq!(read.theme.colors, BuiltIn::Neon.theme().unwrap().colors);
    assert!(read.picture.is_none());
    assert_eq!(read.warnings, []);
}

/// F500: every problem of the file and that of its image, at once.
#[test]
fn all_the_problems_are_listed_with_that_of_the_image() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("nuit.toml");
    let broken = theme("Dark", Some("fond.png"))
        .replace("text = \"#ECEAE3\"", "text = \"white\"")
        .replace("title = \"geist\"", "title = \"comic\"");
    std::fs::write(&file, broken).unwrap();
    let rejected = rejected(read_theme(&file));
    let keys: Vec<_> = rejected.problems().iter().map(|p| p.key.as_str()).collect();
    assert_eq!(
        keys,
        ["name", "colors.text", "fonts.title", "backdrop.image.file"]
    );
    let last = &rejected.problems()[3];
    assert_eq!(last.kind, ProblemKind::Image(ImageProblem::Missing));
}

/// F499, F500: a file too heavy is one problem, without being read whole; a
/// file that is not there, or a folder, cannot be read.
#[test]
fn a_file_too_heavy_or_unreadable_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("nuit.toml");
    std::fs::write(&file, vec![b'#'; 4 * MAX_THEME_BYTES]).unwrap();
    let rejected = rejected(read_theme(&file));
    assert_eq!(rejected.problems().len(), 1);
    assert_eq!(rejected.problems()[0].kind, ProblemKind::TooHeavy);
    for path in [dir.path().join("absent.toml"), dir.path().to_path_buf()] {
        let refusal = read_theme(&path).unwrap_err();
        let expected = matches!(
            (path.is_dir(), &refusal),
            (true, ImportRefusal::NotAFile) | (false, ImportRefusal::Unreadable(_))
        );
        assert!(expected, "{path:?}: {refusal:?}");
    }
}

/// F502: an image absent, empty, too heavy, or that is not one.
#[test]
fn an_image_that_does_not_suit_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let alone = write(dir.path(), "Nuit", Some("fond.png"));
    std::fs::remove_file(dir.path().join("fond.png")).unwrap();
    assert_eq!(image_problem(read_theme(&alone)), ImageProblem::Missing);
    std::fs::create_dir(dir.path().join("fond.png")).unwrap();
    assert_eq!(image_problem(read_theme(&alone)), ImageProblem::Missing);

    let whole = plain_png(300, 200, RED);
    let mut heavy = whole.clone();
    heavy.resize(usize::try_from(MAX_IMAGE_BYTES).unwrap(), 0);
    assert!(with_image(&heavy).is_ok(), "at the bound");
    heavy.push(0);
    assert_eq!(image_problem(with_image(&heavy)), ImageProblem::TooHeavy);
    for bytes in [b"" as &[u8], b"text", &whole[..60], &gif()] {
        assert_eq!(image_problem(with_image(bytes)), ImageProblem::NotAnImage);
    }
}

/// F502: the sides the header announces are judged before any pixel is
/// decoded: these files hold none.
#[test]
fn an_image_that_announces_too_many_pixels_is_refused_on_its_header() {
    for (width, height) in [(u16::MAX, u16::MAX), (8_000, 4_001)] {
        let problem = image_problem(with_image(&lying_jpeg(width, height)));
        assert_eq!(problem, ImageProblem::TooManyPixels, "{width} × {height}");
    }
}

/// F502: nothing outside the folder of the theme is read, nor a file that
/// would never end.
#[cfg(unix)]
#[test]
fn a_link_or_a_named_pipe_is_not_an_image() {
    let outside = tempfile::tempdir().unwrap();
    let secret = outside.path().join("secret.png");
    std::fs::write(&secret, plain_png(8, 8, RED)).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = write(dir.path(), "Nuit", Some("fond.png"));
    let image = dir.path().join("fond.png");
    std::fs::remove_file(&image).unwrap();
    std::os::unix::fs::symlink(&secret, &image).unwrap();
    assert_eq!(image_problem(read_theme(&file)), ImageProblem::Missing);
    std::fs::remove_file(&image).unwrap();
    let made = std::process::Command::new("mkfifo").arg(&image).status();
    assert!(made.unwrap().success());
    assert_eq!(image_problem(read_theme(&file)), ImageProblem::Missing);
    // Chosen itself, a pipe is refused too; a link is followed.
    assert_eq!(read_theme(&image).unwrap_err(), ImportRefusal::NotAFile);
    let link = outside.path().join("link.toml");
    std::os::unix::fs::symlink(write(dir.path(), "Jour", None), &link).unwrap();
    assert!(read_theme(&link).is_ok());
}

/// F502: whatever its size, no more than the bound and one byte is read.
#[test]
fn a_file_is_never_read_past_its_bound() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    for (length, read) in [(9, 9), (10, 10), (11, 11), (5_000, 11)] {
        std::fs::write(&file, vec![0; length]).unwrap();
        let bytes = read_bounded(&file, 10, Links::Refused).unwrap();
        assert_eq!(bytes.len(), read);
    }
}

/// F502: PNG, JPEG and WebP; the metadata go, the orientation is applied.
#[test]
fn an_image_is_kept_upright_without_its_metadata() {
    let source = quarters();
    for bytes in [
        png(&DynamicImage::ImageRgb8(source.clone())),
        jpeg(&source),
        webp(&source),
    ] {
        let image = shown(&with_image(&bytes).unwrap());
        assert_eq!(image.dimensions(), (64, 32));
        assert!(close(*image.get_pixel(8, 8), RED));
        assert!(close(*image.get_pixel(56, 24), WHITE));
    }
    // Orientation 6: to be turned a quarter to the right.
    let photo = with_exif(&jpeg(&source), 6);
    assert!(exif_of(&photo).is_some());
    let theme = with_image(&photo).unwrap();
    let image = shown(&theme);
    assert_eq!(image.dimensions(), (32, 64));
    assert!(close(*image.get_pixel(4, 8), BLUE));
    assert!(close(*image.get_pixel(28, 56), GREEN));
    let kept = |needle: &[u8]| theme.file.windows(needle.len()).any(|part| part == needle);
    assert!(!kept(b"Exif"), "no metadata in the client folder");
}

/// F502, X8: a large image is brought within the bounds, and the heaviest one
/// under 1 MiB.
#[test]
fn a_large_image_is_reduced() {
    for (from, to) in [((3_000, 3_000), (1_920, 1_920)), ((20_000, 2), (2_560, 1))] {
        let opened = picture::open(&plain_png(from.0, from.1, RED)).unwrap();
        let (bytes, _) = picture::prepare(opened, BACKGROUND).unwrap();
        let kept = decoded(&bytes);
        assert_eq!((kept.width(), kept.height()), to);
    }

    // Noise: the worst case of a JPEG.
    let mut seed = 1_u32;
    let noise = RgbImage::from_fn(1_600, 1_200, |_, _| {
        image::Rgb([(); 3].map(|()| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed.to_be_bytes()[0]
        }))
    });
    let (bytes, _) = picture::prepare(upright(DynamicImage::ImageRgb8(noise)), BACKGROUND).unwrap();
    assert!(bytes.len() as u64 <= MAX_PREPARED_BYTES);
    let kept = decoded(&bytes);
    assert_eq!(kept.width() * 3, kept.height() * 4, "same proportions");
}

/// F501, F502: a transparent image is laid on the background of the theme,
/// where it is drawn; its tones are those then seen.
#[test]
fn a_transparent_image_lets_the_background_be_seen() {
    let half = RgbaImage::from_fn(64, 64, |x, _| match x {
        0..32 => Rgba([0, 0, 0, 0]),
        _ => Rgba([255, 255, 255, 255]),
    });
    let (bytes, tones) =
        picture::prepare(upright(DynamicImage::ImageRgba8(half)), BACKGROUND).unwrap();
    let image = decoded(&bytes).to_rgb8();
    assert!(close(*image.get_pixel(8, 32), BACKGROUND.components()));
    let tones = tones.unwrap();
    assert_eq!(tones.darkest, BACKGROUND);
    assert_eq!(tones.lightest, Rgb::new(255, 255, 255));
}

/// F502: the hidden color of the transparent pixels does not come out when the
/// image is reduced: white stripes on a white background stay white.
#[test]
fn a_transparent_image_is_reduced_without_dark_fringes() {
    let stripes = RgbaImage::from_fn(5_120, 40, |x, _| match x % 2 {
        0 => Rgba([0, 0, 0, 0]),
        _ => Rgba([255, 255, 255, 255]),
    });
    let white = Rgb::new(255, 255, 255);
    let opened = upright(DynamicImage::ImageRgba8(stripes));
    let (_, tones) = picture::prepare(opened, white).unwrap();
    assert_eq!(tones.unwrap().darkest, white);
}

/// F501: a text hard to read on the image is a warning, one for each color,
/// and the theme is imported all the same.
#[test]
fn a_light_image_under_a_thin_veil_warns_without_refusing() {
    let dir = tempfile::tempdir().unwrap();
    let file = write(dir.path(), "Nuit", Some("fond.png"));
    assert_eq!(read_theme(&file).unwrap().warnings, [], "a dark image");
    std::fs::write(dir.path().join("fond.png"), plain_png(64, 36, WHITE)).unwrap();
    let thin = theme("Nuit", Some("fond.png")).replace("#0E0F13 90%", "#0E0F13 30%");
    std::fs::write(&file, thin).unwrap();
    let warnings = read_theme(&file).unwrap().warnings;
    assert!(warnings.iter().any(|warning| warning.text == "colors.text"));
    let mut texts: Vec<_> = warnings.iter().map(|warning| &warning.text).collect();
    texts.sort();
    texts.dedup();
    assert_eq!(texts.len(), warnings.len());
}

/// F505: the example of the documentation, copied into a file, is imported by
/// the same path as any other, without problem nor warning; so is the one with
/// an image, once the image is beside it.
#[test]
fn the_example_of_the_documentation_is_imported() {
    let document = include_str!("../../../../../../docs/THEMES.md");
    let blocks: Vec<&str> = document
        .split("```toml\n")
        .skip(1)
        .filter_map(|block| Some(block.split_once("```")?.0))
        .collect();
    let block = |start: &str| *blocks.iter().find(|block| block.contains(start)).unwrap();
    let example = block("format = 1");
    let dir = tempfile::tempdir().unwrap();
    let import = |text: &str, dir: &Path| {
        let file = dir.join("mon-theme.toml");
        std::fs::write(&file, text).unwrap();
        read_theme(&file).unwrap()
    };
    let theme = import(example, dir.path());
    assert_eq!(theme.name().as_str(), "Néon perso");
    assert_eq!(theme.warnings, []);

    let (before, _) = example.split_once("[[backdrop.blobs]]").unwrap();
    let with_image = format!("{before}{}", block("[backdrop.image]"));
    std::fs::write(dir.path().join("fond.png"), plain_png(64, 36, WHITE)).unwrap();
    let theme = import(&with_image, dir.path());
    assert!(theme.picture.is_some());
    assert_eq!(theme.warnings, []);
}
