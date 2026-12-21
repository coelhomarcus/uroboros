//! The anime the user watches. Its tab is there before its catalogue, which comes next.

use gpui_kit::assets::IconName;
use gpui_kit::component::v_flex;
use gpui_kit::{prelude::*, *};

use crate::widgets::empty_state;

pub fn render() -> Div {
    v_flex().size_full().child(empty_state(
        IconName::Tv,
        "Nenhum anime ainda",
        "Em breve os animes entram aqui, adicionados por você, como os jogos na Biblioteca.",
    ))
}
