//! The themes the client has at hand: the five of Disvoice, read once at
//! launch by the same code as any other file (F493), and the imported ones
//! (F499 to F504), read by [`import`], kept by [`library`] and [`disk`], and
//! those of the servers (F506 to F511), kept by [`server`].
//! Which one applies is said by [`shown`], and nowhere else.
//!
//! A built-in theme that cannot be read is a bug of the build that the tests
//! of `disvoice-theme` catch. Were it to happen all the same, the client
//! starts without that theme, says why in its log, and another takes its
//! place; with none left, the launch fails with a sentence.

pub(crate) mod disk;
mod file;
pub(crate) mod import;
pub(crate) mod library;
mod picture;
pub(crate) mod server;
pub(crate) mod shown;
mod source;

use std::sync::Arc;

use disvoice_protocol::ThemeId;
use disvoice_theme::{BuiltIn, Problem, Rejected, Theme};

use super::backdrop::BackdropPicture;
use super::interface_prefs::{Appearance, ThemeChoice};
use crate::address::ServerAddress;
use library::{ImportedId, Library};
use server::ServerCopies;
use server::session::Sessions;
use shown::{Candidate, Scene};

/// None of the themes of Disvoice can be read: nothing can be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("no theme of Disvoice can be read, see the log: this build is damaged")]
pub struct NoTheme;

/// The image of a theme, in the file of its copy in the client folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PictureOf {
    /// An imported theme.
    Imported(ImportedId),
    /// The theme of the server at this address.
    Server(ServerAddress, ThemeId),
}

/// The themes that can be applied, one at least.
#[derive(Debug, Clone)]
pub(crate) struct Themes {
    built_in: Vec<(BuiltIn, Arc<Theme>)>,
    /// The first that could be read, when neither the one wanted nor that of
    /// the system could.
    last_resort: Arc<Theme>,
    /// The imported ones; none until [`Self::with_imported`].
    pub(crate) imported: Library,
    /// Those of the servers; none until [`Self::with_servers`].
    pub(crate) servers: ServerCopies,
    /// What the connected servers say of theirs.
    pub(crate) sessions: Sessions,
    /// Image of the theme that applies, asked from the disk once.
    followed: Option<PictureOf>,
}

impl Themes {
    /// Reads the five themes of Disvoice.
    pub(crate) fn load() -> Result<Self, NoTheme> {
        Self::readable(BuiltIn::ALL.map(|theme| (theme, theme.theme())))
    }

    /// Keeps those that could be read; the others are logged.
    fn readable(
        read: impl IntoIterator<Item = (BuiltIn, Result<Theme, Rejected>)>,
    ) -> Result<Self, NoTheme> {
        let mut built_in = Vec::new();
        for (name, theme) in read {
            match theme {
                Ok(theme) => built_in.push((name, Arc::new(theme))),
                Err(rejected) => report(name, &rejected),
            }
        }
        let (_, first) = built_in.first().ok_or(NoTheme)?;
        let last_resort = Arc::clone(first);
        Ok(Self {
            built_in,
            last_resort,
            imported: Library::default(),
            servers: ServerCopies::default(),
            sessions: Sessions::default(),
            followed: None,
        })
    }

    /// The same, with the imported themes.
    pub(crate) fn with_imported(self, imported: Library) -> Self {
        Self { imported, ..self }
    }

    /// The same, with the copies of the themes of the servers.
    pub(crate) fn with_servers(self, servers: ServerCopies) -> Self {
        Self { servers, ..self }
    }

    fn get(&self, wanted: &Candidate) -> Option<&Arc<Theme>> {
        match wanted {
            Candidate::Server(address) => self.servers.get(address).map(|copy| copy.theme()),
            Candidate::BuiltIn(wanted) => {
                let mut themes = self.built_in.iter();
                themes.find_map(|(name, theme)| (name == wanted).then_some(theme))
            }
            Candidate::Imported(id) => self.imported.theme(*id),
        }
    }

    /// The candidate that applies, with its theme.
    fn applied(&self, scene: &Scene) -> Option<(Candidate, &Arc<Theme>)> {
        let mut candidates = shown::candidates(scene);
        candidates.find_map(|candidate| {
            let theme = self.get(&candidate)?;
            Some((candidate, theme))
        })
    }

    /// Can this theme be chosen? An imported one, only while it can be read.
    pub(crate) fn offers(&self, choice: ThemeChoice) -> bool {
        match choice {
            ThemeChoice::Imported(id) => self.imported.theme(id).is_some(),
            ThemeChoice::System
            | ThemeChoice::Light
            | ThemeChoice::Dark
            | ThemeChoice::Neon
            | ThemeChoice::BlackAndRed
            | ThemeChoice::LightLines => true,
        }
    }

    /// Theme of the member for this choice and this system appearance, outside
    /// any server.
    pub(crate) fn shown(&self, choice: ThemeChoice, system: Appearance) -> Arc<Theme> {
        self.in_scene(&Scene::of_member(choice, system))
    }

    /// Theme to apply.
    pub(crate) fn in_scene(&self, scene: &Scene) -> Arc<Theme> {
        let applied = self.applied(scene);
        Arc::clone(applied.map_or(&self.last_resort, |(_, theme)| theme))
    }

    /// Image of the theme that applies, if it has one and once in memory.
    pub(crate) fn picture(&self, scene: &Scene) -> Option<BackdropPicture> {
        self.held(&self.picture_of(scene)?).cloned()
    }

    fn held(&self, wanted: &PictureOf) -> Option<&BackdropPicture> {
        match wanted {
            PictureOf::Imported(id) => self.imported.picture(*id),
            PictureOf::Server(address, _) => self.servers.picture(address),
        }
    }

    /// The image of the theme that applies, if its file has one.
    fn picture_of(&self, scene: &Scene) -> Option<PictureOf> {
        match self.applied(scene)? {
            // No theme of Disvoice has one.
            (Candidate::BuiltIn(_), _) => None,
            (Candidate::Imported(id), theme) => {
                let image = theme.backdrop.image.as_ref();
                image.map(|_| PictureOf::Imported(id))
            }
            (Candidate::Server(address), _) => {
                let copy = self.servers.get(&address)?;
                let id = copy.keeps_image().then(|| copy.id())?;
                Some(PictureOf::Server(address, id))
            }
        }
    }

    /// `scene` is on screen: the image of any other theme leaves the memory.
    /// Returns the one to read, once for each theme that comes to apply: a
    /// reading that fails is not begun again in a loop.
    pub(crate) fn follow(&mut self, scene: &Scene) -> Option<PictureOf> {
        let wanted = self.picture_of(scene);
        let (imported, server) = match &wanted {
            None => (None, None),
            Some(PictureOf::Imported(id)) => (Some(*id), None),
            Some(PictureOf::Server(address, id)) => (None, Some((address, *id))),
        };
        self.imported.release_all_but(imported);
        self.servers.release_all_but(server);
        if wanted == self.followed {
            return None;
        }
        self.followed.clone_from(&wanted);
        wanted.filter(|wanted| self.held(wanted).is_none())
    }

    /// Every image in memory, whether its theme applies or not.
    #[cfg(test)]
    pub(crate) fn in_memory(&self) -> Vec<PictureOf> {
        let imported = self.imported.held().map(PictureOf::Imported);
        let server = self.servers.held();
        let server = server.map(|(address, id)| PictureOf::Server(address, id));
        imported.into_iter().chain(server).collect()
    }

    /// The two themes "System" goes between, light then dark: their backdrops
    /// are prepared ahead, so that the system changes without a flash.
    pub(crate) fn of_system(&self) -> [Arc<Theme>; 2] {
        [Appearance::Light, Appearance::Dark].map(|system| self.shown(ThemeChoice::System, system))
    }
}

/// Logs why a theme of Disvoice is missing, one line per problem.
fn report(name: BuiltIn, rejected: &Rejected) {
    tracing::error!("built-in theme {name:?} left out: {rejected}");
    for Problem { line, key, kind } in rejected.problems() {
        tracing::error!("built-in theme {name:?}, line {line:?}, key \"{key}\": {kind:?}");
    }
}

#[cfg(test)]
#[path = "tests/disk.rs"]
mod disk_tests;
#[cfg(test)]
#[path = "tests/import.rs"]
mod import_tests;
#[cfg(test)]
#[path = "tests/samples.rs"]
pub(crate) mod samples;
#[cfg(test)]
#[path = "tests/server.rs"]
mod server_tests;
#[cfg(test)]
#[path = "tests/session.rs"]
mod session_tests;
#[cfg(test)]
mod tests;
