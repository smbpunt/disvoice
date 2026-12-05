//! Fenêtre du partage regardé (F154) : où l'ouvrir. Taille et position
//! gardées, si l'écran gardé est encore branché et que la fenêtre s'y voit
//! encore ; sinon au centre de l'écran principal. Logique pure : la liste
//! des écrans vient de l'interface.
//!
//! Repère : celui que GPUI donne, le même pour l'écran et pour la fenêtre
//! qu'on y ouvre. Sous Windows, coordonnées globales ; sous macOS, chaque
//! écran a son origine en (0, 0) et la fenêtre est placée par rapport à son
//! écran. La règle ne compare une fenêtre qu'à son propre écran : elle vaut
//! dans les deux repères. Les tests prennent le repère global.

use serde::{Deserialize, Serialize};

/// Taille de la fenêtre à sa première ouverture, en points.
const FIRST_SIZE: (u32, u32) = (960, 540);

/// Part de la fenêtre qui doit rester sur son écran, en points, dans
/// chaque sens, pour qu'on puisse encore l'attraper.
const MIN_VISIBLE: i64 = 64;

/// Rectangle en points de l'écran (origine en haut à gauche), de taille
/// non nulle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "RawRect")]
pub struct ScreenRect {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

#[derive(Deserialize)]
struct RawRect {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

impl TryFrom<RawRect> for ScreenRect {
    type Error = &'static str;

    fn try_from(raw: RawRect) -> Result<Self, Self::Error> {
        Self::new(raw.x, raw.y, raw.width, raw.height).ok_or("rectangle vide")
    }
}

impl ScreenRect {
    /// Rectangle ; `None` si sa largeur ou sa hauteur est nulle.
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Option<Self> {
        (width > 0 && height > 0).then_some(Self {
            x,
            y,
            width,
            height,
        })
    }

    /// Bord gauche.
    pub fn x(self) -> i32 {
        self.x
    }

    /// Bord haut.
    pub fn y(self) -> i32 {
        self.y
    }

    /// Largeur.
    pub fn width(self) -> u32 {
        self.width
    }

    /// Hauteur.
    pub fn height(self) -> u32 {
        self.height
    }

    /// Largeur et hauteur communes aux deux rectangles.
    fn overlap(self, other: Self) -> (i64, i64) {
        let span = |start: i32, length: u32, other_start: i32, other_length: u32| {
            let end = i64::from(start) + i64::from(length);
            let other_end = i64::from(other_start) + i64::from(other_length);
            end.min(other_end) - i64::from(start).max(i64::from(other_start))
        };
        (
            span(self.x, self.width, other.x, other.width),
            span(self.y, self.height, other.y, other.height),
        )
    }

    /// Même place, taille réduite à celle de `area` au besoin.
    fn fitted_to(self, area: Self) -> Self {
        Self {
            width: self.width.min(area.width),
            height: self.height.min(area.height),
            ..self
        }
    }

    /// Rectangle de cette taille (réduite à celle de `area` au besoin),
    /// centré dans `area`.
    fn centered_in(self, area: Self) -> Self {
        let width = self.width.min(area.width);
        let height = self.height.min(area.height);
        let offset = |outer: u32, inner: u32| {
            // `inner <= outer` : la moitié de l'écart tient dans un i32.
            i32::try_from((outer - inner) / 2).unwrap_or(0)
        };
        Self {
            x: area.x.saturating_add(offset(area.width, width)),
            y: area.y.saturating_add(offset(area.height, height)),
            width,
            height,
        }
    }
}

/// Écran branché, tel que le système le décrit.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Screen {
    /// Identifiant stable d'un lancement à l'autre.
    pub id: String,
    /// Place et taille de l'écran.
    pub bounds: ScreenRect,
}

/// Place de la fenêtre du partage : son écran et son rectangle, dans les
/// coordonnées que le système donne pour cet écran.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WindowPlacement {
    /// Identifiant de l'écran.
    pub screen: String,
    /// Place et taille de la fenêtre.
    pub bounds: ScreenRect,
}

/// Où ouvrir la fenêtre du partage (F154) : à la place gardée si son
/// écran est encore là et qu'elle s'y voit assez pour être attrapée ;
/// sinon au centre de l'écran principal, avec la taille gardée (ou celle
/// d'une première ouverture). La taille ne dépasse jamais celle de
/// l'écran. `screens` : tous les écrans branchés.
pub fn viewer_window_placement(
    saved: Option<&WindowPlacement>,
    primary: &Screen,
    screens: &[Screen],
) -> WindowPlacement {
    if let Some(saved) = saved
        && let Some(screen) = screens
            .iter()
            .find(|screen| screen.id == saved.screen && visible_on(saved.bounds, screen.bounds))
    {
        return WindowPlacement {
            screen: saved.screen.clone(),
            bounds: saved.bounds.fitted_to(screen.bounds),
        };
    }
    let size = saved.map_or_else(
        || ScreenRect {
            x: 0,
            y: 0,
            width: FIRST_SIZE.0,
            height: FIRST_SIZE.1,
        },
        |saved| saved.bounds,
    );
    WindowPlacement {
        screen: primary.id.clone(),
        bounds: size.centered_in(primary.bounds),
    }
}

/// La fenêtre se voit-elle assez sur cet écran ?
fn visible_on(window: ScreenRect, screen: ScreenRect) -> bool {
    let (width, height) = window.overlap(screen);
    let needed = |length: u32| MIN_VISIBLE.min(i64::from(length));
    width >= needed(window.width) && height >= needed(window.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, width: u32, height: u32) -> ScreenRect {
        ScreenRect::new(x, y, width, height).unwrap()
    }

    fn screen(id: &str, bounds: ScreenRect) -> Screen {
        Screen {
            id: id.to_owned(),
            bounds,
        }
    }

    fn placed(id: &str, bounds: ScreenRect) -> WindowPlacement {
        WindowPlacement {
            screen: id.to_owned(),
            bounds,
        }
    }

    /// Écran principal 1920 × 1080 et second écran à sa droite.
    fn two_screens() -> (Screen, Vec<Screen>) {
        let main = screen("principal", rect(0, 0, 1920, 1080));
        let second = screen("second", rect(1920, 0, 2560, 1440));
        (main.clone(), vec![main, second])
    }

    /// Première ouverture : au centre de l'écran principal.
    #[test]
    fn first_opening_is_centered_on_the_primary_screen() {
        let (main, screens) = two_screens();
        let placement = viewer_window_placement(None, &main, &screens);
        assert_eq!(placement, placed("principal", rect(480, 270, 960, 540)));
    }

    /// F154 : la place gardée sur le second écran est reprise telle quelle.
    #[test]
    fn a_saved_place_on_a_present_screen_is_kept() {
        let (main, screens) = two_screens();
        let saved = placed("second", rect(2100, 200, 1280, 720));
        assert_eq!(
            viewer_window_placement(Some(&saved), &main, &screens),
            saved
        );
    }

    /// F154 : écran gardé débranché, la fenêtre revient au centre de
    /// l'écran principal, avec sa taille.
    #[test]
    fn a_missing_screen_brings_the_window_to_the_primary_center() {
        let main = screen("principal", rect(0, 0, 1920, 1080));
        let saved = placed("second", rect(2100, 200, 1280, 720));
        let placement = viewer_window_placement(Some(&saved), &main, std::slice::from_ref(&main));
        assert_eq!(placement, placed("principal", rect(320, 180, 1280, 720)));
    }

    /// Écran présent mais fenêtre hors de sa surface (définition changée) :
    /// centre de l'écran principal ; taille réduite à celle de l'écran.
    #[test]
    fn a_window_out_of_its_screen_is_centered() {
        let (main, screens) = two_screens();
        let saved = placed("second", rect(4460, 1400, 3000, 2000));
        let placement = viewer_window_placement(Some(&saved), &main, &screens);
        assert_eq!(placement, placed("principal", rect(0, 0, 1920, 1080)));
        // Assez visible : gardée.
        let edge = placed("principal", rect(1920 - 64, 1080 - 64, 800, 600));
        assert_eq!(viewer_window_placement(Some(&edge), &main, &screens), edge);
    }

    /// Place visible mais plus grande que son écran (définition baissée) :
    /// même place, taille ramenée à celle de l'écran.
    #[test]
    fn a_saved_size_never_exceeds_its_screen() {
        let (main, screens) = two_screens();
        let saved = placed("principal", rect(100, 50, 2500, 1600));
        let placement = viewer_window_placement(Some(&saved), &main, &screens);
        assert_eq!(placement, placed("principal", rect(100, 50, 1920, 1080)));
    }

    #[test]
    fn an_empty_rectangle_is_refused() {
        assert_eq!(ScreenRect::new(0, 0, 0, 10), None);
        let text = r#"{"screen":"a","bounds":{"x":0,"y":0,"width":0,"height":5}}"#;
        assert!(serde_json::from_str::<WindowPlacement>(text).is_err());
    }
}
