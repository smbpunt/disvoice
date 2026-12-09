//! Document analysé : blocs, lignes et morceaux.

/// Texte d'un message découpé pour l'affichage : une suite de blocs.
///
/// Rendu par [`parse`](crate::parse) (canal avec mise en forme) ou par
/// [`plain`](crate::plain) (canal sans mise en forme).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Document {
    /// Blocs dans l'ordre du texte.
    pub blocks: Vec<Block>,
}

/// Bloc d'un document (F191). Les blocs ne s'emboîtent pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// Lignes ordinaires voisines, lignes vides comprises.
    Paragraph(Vec<Line>),
    /// Bloc de code entre deux lignes `` ``` `` : son contenu tel qu'écrit,
    /// lignes séparées par `\n`, sans le mot de langage (F192).
    Code(String),
    /// Citation : lignes voisines commençant par `> `, sans ce signe.
    Quote(Vec<Line>),
    /// Liste à puces : lignes voisines commençant par `- `, sans ce signe.
    BulletList(Vec<Line>),
    /// Liste numérotée : lignes voisines commençant par un nombre suivi de
    /// `. `.
    NumberedList(Vec<NumberedItem>),
}

/// Élément d'une liste numérotée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberedItem {
    /// Numéro tel qu'écrit (chiffres ASCII, sans le point), affiché tel quel.
    pub number: String,
    /// Texte de l'élément, après `. `.
    pub line: Line,
}

/// Une ligne de texte : ses morceaux, dans l'ordre. Une mise en forme ne
/// traverse jamais une ligne (F190).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Line {
    /// Morceaux de la ligne ; vide pour une ligne vide.
    pub pieces: Vec<Piece>,
}

/// Morceau d'une ligne : visible tel quel, ou caché dans un spoiler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// Morceau visible.
    Span(Span),
    /// Spoiler (`||…||`, F193) : ses morceaux, masqués jusqu'au clic. Un
    /// spoiler écrit dans un autre se fond dans celui qui l'entoure.
    Spoiler(Vec<Span>),
}

/// Morceau élémentaire de texte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Span {
    /// Texte ordinaire avec ses styles.
    Text {
        /// Texte affiché, signes de mise en forme retirés.
        text: String,
        /// Styles appliqués.
        style: Style,
    },
    /// Code en ligne (`` `…` ``) : affiché tel quel, sans style, sans lien ni
    /// mention (F192).
    Code(String),
    /// Lien (F201) : le texte affiché est exactement l'adresse ouverte (F202).
    Link {
        /// Adresse, `http://` ou `https://`.
        url: String,
        /// Styles appliqués (un lien peut être en gras).
        style: Style,
    },
}

impl Span {
    /// Texte affiché du morceau : le texte, le code ou l'adresse.
    pub(crate) fn text(&self) -> &str {
        match self {
            Self::Text { text, .. } | Self::Code(text) | Self::Link { url: text, .. } => text,
        }
    }
}

/// Styles d'un texte, qui se combinent librement (F190).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    /// Gras (`**…**`).
    pub bold: bool,
    /// Italique (`*…*`).
    pub italic: bool,
    /// Barré (`~~…~~`).
    pub strike: bool,
}
