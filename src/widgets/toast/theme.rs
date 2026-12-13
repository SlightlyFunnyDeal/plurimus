//! What a toast is about, and how each kind looks and lives.

use core::time::Duration;

use bevy_color::Color;
use bevy_ecs::prelude::{Component, Resource};

/// What a toast is about. Plurimus ships four kinds; an app names its own
/// with [`ToastKind::new`] and gives it a [`ToastLook`] in [`ToastTheme`].
/// Two kinds are the same kind when their names are equal.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ToastKind(&'static str);

impl ToastKind {
    /// News: lives 4 s by default.
    pub const INFO: Self = Self("info");
    /// Something finished: lives 4 s by default.
    pub const SUCCESS: Self = Self("success");
    /// Something to notice: lives 8 s by default.
    pub const WARNING: Self = Self("warning");
    /// Something failed: stays until dismissed by default.
    pub const ERROR: Self = Self("error");

    /// A kind of the app's own, named `name`.
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }
}

/// How a toast of one kind looks, and how long it lives.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ToastLook {
    /// How long a toast lives; `None` stays until dismissed.
    pub life: Option<Duration>,
    /// The toast's ground. Without one a toast shows what lies beneath it.
    pub background: Color,
    /// The toast's border.
    pub border: Color,
    /// The message's text.
    pub text: Color,
    /// The run along the bottom edge that shows the time left;
    /// [`Color::NONE`] shows none.
    pub countdown: Color,
}

impl ToastLook {
    /// A look living 4 s, with its countdown in the border's colour.
    #[must_use]
    pub const fn new(background: Color, border: Color, text: Color) -> Self {
        Self {
            life: Some(Duration::from_secs(4)),
            background,
            border,
            text,
            countdown: border,
        }
    }

    /// The same look living `life`; `None` stays until dismissed.
    #[must_use]
    pub const fn with_life(mut self, life: Option<Duration>) -> Self {
        self.life = life;
        self
    }

    /// The same look on `background`.
    #[must_use]
    pub const fn with_background(mut self, background: Color) -> Self {
        self.background = background;
        self
    }

    /// The same look with a `border`.
    #[must_use]
    pub const fn with_border(mut self, border: Color) -> Self {
        self.border = border;
        self
    }

    /// The same look with `text`.
    #[must_use]
    pub const fn with_text(mut self, text: Color) -> Self {
        self.text = text;
        self
    }

    /// The same look with a `countdown`; [`Color::NONE`] shows none.
    #[must_use]
    pub const fn with_countdown(mut self, countdown: Color) -> Self {
        self.countdown = countdown;
        self
    }
}

const GROUND: Color = Color::srgb_u8(0x1c, 0x1c, 0x24);
const INK: Color = Color::srgb_u8(0xe4, 0xe4, 0xe8);

const INFO_LOOK: ToastLook = ToastLook::new(GROUND, Color::srgb_u8(0x5f, 0x8f, 0xd7), INK);

/// The look of every [`ToastKind`]. A kind the theme does not name looks
/// like [`ToastKind::INFO`].
///
/// The default gives the four stock kinds their lives - info and success
/// 4 s, warning 8 s, error until dismissed - and fixed RGB colours on a dark
/// ground, the same in a terminal and a window.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct ToastTheme {
    looks: Vec<(ToastKind, ToastLook)>,
}

impl Default for ToastTheme {
    fn default() -> Self {
        Self {
            looks: vec![
                (ToastKind::INFO, INFO_LOOK),
                (
                    ToastKind::SUCCESS,
                    ToastLook::new(GROUND, Color::srgb_u8(0x5f, 0xaf, 0x6f), INK),
                ),
                (
                    ToastKind::WARNING,
                    ToastLook::new(GROUND, Color::srgb_u8(0xd7, 0xaf, 0x5f), INK)
                        .with_life(Some(Duration::from_secs(8))),
                ),
                (
                    ToastKind::ERROR,
                    ToastLook::new(GROUND, Color::srgb_u8(0xd7, 0x5f, 0x5f), INK).with_life(None),
                ),
            ],
        }
    }
}

impl ToastTheme {
    /// The same theme with `kind` looking like `look`.
    #[must_use]
    pub fn with(mut self, kind: ToastKind, look: ToastLook) -> Self {
        match self.looks.iter_mut().find(|(named, _)| *named == kind) {
            Some((_, standing)) => *standing = look,
            None => self.looks.push((kind, look)),
        }
        self
    }

    /// How `kind` looks: its own look, or [`ToastKind::INFO`]'s.
    #[must_use]
    pub fn look(&self, kind: ToastKind) -> &ToastLook {
        let named = |wanted: ToastKind| {
            self.looks
                .iter()
                .find(|(named, _)| *named == wanted)
                .map(|(_, look)| look)
        };
        named(kind)
            .or_else(|| named(ToastKind::INFO))
            .unwrap_or(&INFO_LOOK)
    }
}
