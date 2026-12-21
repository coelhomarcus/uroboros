//! A field that holds one of a few options, or none: a click on the chosen one takes it back, since
//! what the field says was never asked of what came before it.

use gpui_kit::{prelude::*, *};
use uroboros_shared::{Completion, Medium};

use crate::{
    format,
    widgets::{choice, choices, field},
};

pub struct OneOf<T: 'static> {
    pub value: Option<T>,
    title: &'static str,
    options: &'static [T],
    label: fn(T) -> &'static str,
}

impl<T: Copy + PartialEq + 'static> OneOf<T> {
    pub fn new(
        title: &'static str,
        options: &'static [T],
        label: fn(T) -> &'static str,
        value: Option<T>,
    ) -> Self {
        Self {
            value,
            title,
            options,
            label,
        }
    }
}

/// How far a playthrough went.
pub fn completion(value: Option<Completion>) -> OneOf<Completion> {
    OneOf::new("Até onde foi", &Completion::ALL, format::completion, value)
}

/// How the user has a game.
pub fn medium(value: Option<Medium>) -> OneOf<Medium> {
    OneOf::new("Como você tem", &Medium::ALL, format::medium, value)
}

impl<T: Copy + PartialEq + 'static> Render for OneOf<T> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active = (self.value).and_then(|value| self.options.iter().position(|&o| o == value));
        let options = self.options.iter().enumerate().map(|(i, &option)| {
            let selected = self.value == Some(option);
            choice(("one-of", i), (self.label)(option), selected).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.value = (!selected).then_some(option);
                    cx.notify();
                },
            ))
        });
        field(self.title, choices(active, options))
    }
}
