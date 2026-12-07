//! How a widget looks: the app's [`UiTheme`], the [`UiStyle`] and
//! [`StylistDisabled`] escapes from it, and the stylist engine - the
//! [`StylistCache`] every stylist gates its redraw on.

mod stylist;
mod theme;

pub use stylist::{
    LabeledQuery, StateQuery, Stylable, StylistCache, UiLabel, decorate, hashed_bits, observed,
    restyle,
};
pub use theme::{InteractionState, StylistDisabled, UiStyle, UiTheme};
