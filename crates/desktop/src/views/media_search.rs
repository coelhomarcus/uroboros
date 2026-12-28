//! What the search of the games ([`SearchPanel`]) needs to find anime, manga and comics too.

use std::marker::PhantomData;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{prelude::*, *};
use uroboros_shared::MediaSource;

use super::media::{self, Input as _, Media};
use crate::{
    api::{Api, ApiResult},
    logos::Logo,
    state::{AppState, save_media},
    toast,
    views::{
        game_form::text_input,
        search_panel::{Finds, Line, SearchPanel},
    },
    widgets::Shape,
};

/// Those of one kind.
pub struct Works<M>(PhantomData<M>);

impl<M: Media> Finds for Works<M> {
    type Source = MediaSource;
    /// Each with the site it came from.
    type Found = (MediaSource, M::Input);

    const SOURCES: &'static [MediaSource] = M::SOURCES;
    const SHAPE: Shape = Shape::Poster;

    fn usual(state: &AppState) -> MediaSource {
        // MyAnimeList can only be asked with a Client ID; AniList takes nothing.
        (M::SOURCES.iter().copied())
            .find(|source| *source != MediaSource::Mal || state.integrations.mal)
            .unwrap_or(M::SOURCES[0])
    }

    fn site(source: MediaSource) -> (Logo, &'static str) {
        media::site(source)
    }

    async fn search(api: Api, source: MediaSource, query: String) -> ApiResult<Vec<Self::Found>> {
        M::search(api, source, query).await
    }

    fn refuses(source: MediaSource, query: &str) -> Option<(&'static str, &'static str)> {
        (source == MediaSource::Mal && query.chars().count() < 3).then_some((
            "Digite ao menos 3 letras",
            "O MyAnimeList só busca a partir de três letras.",
        ))
    }

    fn about(source: MediaSource) -> String {
        format!("A busca é no {}. {}", media::site(source).1, M::TEXT.finds)
    }

    fn try_instead() -> &'static str {
        match M::SOURCES {
            [MediaSource::ComicVine] => "Tente o título em inglês, sem o número da edição.",
            [MediaSource::Tmdb] => "Tente o título original, ou como saiu no Brasil.",
            _ => "Tente o título em japonês romanizado, ou em inglês.",
        }
    }

    fn missing_key(source: MediaSource) -> String {
        match source {
            MediaSource::Mal => "Falta o Client ID do MyAnimeList em Configurações > Integrações, \
                                 onde está como criar o seu. O AniList busca sem ele."
                .into(),
            _ => format!(
                "Falta a chave do {} em Configurações > Integrações, onde está como obter.",
                media::site(source).1
            ),
        }
    }

    fn caveat(asked: MediaSource, found: &[Self::Found]) -> Option<&'static str> {
        // AniList did not answer, so MyAnimeList did: the user should know.
        (found.first())
            .is_some_and(|(answered, _)| *answered != asked)
            .then_some("O AniList não respondeu agora. Estes resultados são do MyAnimeList.")
    }

    fn line((_, input): &Self::Found) -> Line {
        let data = input.fields();
        Line {
            title: data.title.clone(),
            other_title: data.other_title().cloned(),
            details: M::details(input).join(" · "),
            summary: data.summary.cloned(),
            tags: data.genres.to_vec(),
            cover_url: data.cover_url.cloned(),
            cover_explicit: data.cover_explicit,
        }
    }

    fn known((_, input): &Self::Found, state: &AppState) -> Option<i64> {
        media::known::<M>(state, input.fields().on_sites()).map(M::id)
    }
}

/// The search that replaces what describes the one `id` of the catalogue with a result the user picks,
/// as [`super::manage::metadata_search`] of a game: one added by its name alone, or linked to the wrong
/// one. Where the user stands with it, and what they wrote, stays.
pub fn metadata_search<M: Media>(
    id: i64,
    title: &str,
    window: &mut Window,
    cx: &mut App,
) -> Entity<SearchPanel<Works<M>>> {
    let query = text_input(title, M::TEXT.name_it, window, cx);
    cx.new(|cx| {
        SearchPanel::<Works<M>>::new(
            query,
            "Usar este",
            move |(_, found), window, cx| use_found::<M>(id, found.clone(), window, cx),
            cx,
        )
        .asking(format!(
            "Que {} é {}?",
            M::GROUP.names().0,
            M::GROUP.agree("este", "esta")
        ))
        .of(id)
        .when_known("Já está no catálogo", media::open_known::<M>)
    })
}

fn use_found<M: Media>(id: i64, found: M::Input, window: &mut Window, cx: &mut App) {
    let Some(mine) = M::find(AppState::get(cx), id).map(|work| work.data().clone()) else {
        return;
    };
    let before = mine.clone();
    window.close_dialog(cx);
    save_media(
        M::KIND,
        id,
        window,
        cx,
        move |api| async move {
            let mut found = M::complete(api.clone(), found).await;
            let total = M::total(&found);
            found.keep(&mine, total);
            M::update(api, id, found).await
        },
        move |result, window, cx| {
            if let Ok(updated) = result {
                AppState::global(cx).update(cx, |state, cx| state.apply(vec![updated.into()], cx));
                let undo = media::undo::<M>(id, before);
                toast::success_with_undo("Informações atualizadas", undo, window, cx);
            }
        },
    );
}
