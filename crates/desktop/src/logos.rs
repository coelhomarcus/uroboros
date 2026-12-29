//! The logos of the services Uroboros works with, as each shows itself: the icon of its
//! own site, or, where the site has none sharp enough, the glyph of Simple Icons (CC0) on its colour.
//! VNDB has only a favicon of 16 pixels, kept as the squares it is made of; that of Comic Vine, as
//! small, is two letters, traced so that they stay sharp.

use std::sync::{Arc, LazyLock};

use gpui_kit::{prelude::*, *};

use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Logo {
    Igdb,
    Vndb,
    Steam,
    Playstation,
    SteamGridDb,
    Rawg,
    DeepL,
    HowLongToBeat,
    AniList,
    MyAnimeList,
    Kitsu,
    ComicVine,
    Tmdb,
    LaunchBox,
    GameTdb,
    GoogleDrive,
}

macro_rules! logo {
    ($format:ident, $file:literal) => {{
        static IMAGE: LazyLock<Arc<Image>> = LazyLock::new(|| {
            let bytes = include_bytes!(concat!("../assets/integrations/", $file)).to_vec();
            Arc::new(Image::from_bytes(ImageFormat::$format, bytes))
        });
        IMAGE.clone()
    }};
}

impl Logo {
    fn image(self) -> Arc<Image> {
        match self {
            Self::Igdb => logo!(Svg, "igdb.svg"),
            Self::Vndb => logo!(Svg, "vndb.svg"),
            Self::Steam => logo!(Svg, "steam.svg"),
            Self::Playstation => logo!(Svg, "playstation.svg"),
            Self::SteamGridDb => logo!(Png, "steamgriddb.png"),
            Self::Rawg => logo!(Png, "rawg.png"),
            Self::DeepL => logo!(Png, "deepl.png"),
            Self::HowLongToBeat => logo!(Png, "howlongtobeat.png"),
            Self::AniList => logo!(Svg, "anilist.svg"),
            Self::MyAnimeList => logo!(Svg, "myanimelist.svg"),
            Self::Kitsu => logo!(Svg, "kitsu.svg"),
            Self::ComicVine => logo!(Svg, "comicvine.svg"),
            Self::Tmdb => logo!(Png, "tmdb.png"),
            Self::LaunchBox => logo!(Svg, "launchbox.svg"),
            Self::GameTdb => logo!(Png, "gametdb.png"),
            Self::GoogleDrive => logo!(Svg, "googledrive.svg"),
        }
    }

    /// A square of `size`, with the rounded corners of an app icon.
    pub fn tile(self, size: Pixels) -> Img {
        img(self.image())
            .flex_none()
            .size(size)
            .rounded(size * 0.22)
            .object_fit(ObjectFit::Cover)
    }

    /// The same, filling a square frame.
    pub fn filling(self) -> Img {
        img(self.image())
            .size_full()
            .rounded(theme::RADIUS_SM)
            .object_fit(ObjectFit::Cover)
    }
}
