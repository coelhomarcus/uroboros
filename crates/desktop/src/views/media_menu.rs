//! What can be done to an anime, a manga or a comic away from its fields: the menu of the gear of its
//! page and that of a right click on its cover, laid out as those of a game ([`super::manage`]).

use gpui_kit::assets::IconName;
use gpui_kit::{App, Window, px};
use uroboros_shared::{MediaKind, MediaSource};

use super::media::{self, Input as _, Media, Record, Seen, put_on, remove, stand};
use crate::{
    menu::{Menu, MenuItem},
    nav::MediaShelf,
    state::{AppState, change, save_media},
    toast,
    views::{
        captures,
        edit_media::{self, EditMedia},
        mal, media_count,
        watch_form::WatchForm,
    },
};

/// For one of the catalogue, in groups: what it is, and where else it is. What is done once in a while
/// goes here, not on the page.
pub fn items<M: Media>(menu: Menu, id: i64, cx: &App) -> Menu {
    let Some(work) = M::find(AppState::get(cx), id) else {
        return menu;
    };
    let source = work.data().fields().source();
    let on = work.data().fields().on_sites();
    let one = M::GROUP.names().0;
    let menu = menu
        .header("Editar")
        .item(
            MenuItem::new(format!("Editar {one}…"), IconName::Pencil).on_click(
                move |window, cx| {
                    EditMedia::<M>::open(id, edit_media::Tab::Details, window, cx);
                },
            ),
        )
        .item(
            MenuItem::new("Adicionar capturas…", IconName::ImagePlus)
                .on_click(move |window, cx| captures::choose(M::owner(id), window, cx)),
        );
    let menu = match source {
        Some((source, _)) => menu.item(
            MenuItem::new(
                format!("Atualizar pelo {}", media::site(source).1),
                IconName::RefreshCw,
            )
            .on_click(move |window, cx| refresh::<M>(id, window, cx)),
        ),
        None => menu,
    };
    let pages = [
        (on.anilist_id).map(|id| {
            let kind = M::KIND.as_str();
            (
                MediaSource::Anilist,
                format!("https://anilist.co/{kind}/{id}"),
            )
        }),
        (on.mal_id).map(|id| (MediaSource::Mal, mal::page(M::KIND, id))),
        (on.comicvine_id).map(|id| {
            (
                MediaSource::ComicVine,
                format!("https://comicvine.gamespot.com/volume/4050-{id}/"),
            )
        }),
        (on.tmdb_id).map(|id| {
            let kind = match M::KIND {
                MediaKind::Film => "movie",
                _ => "tv",
            };
            (
                MediaSource::Tmdb,
                format!("https://www.themoviedb.org/{kind}/{id}"),
            )
        }),
    ];
    let menu = match source {
        Some(_) => menu.header("Abrir"),
        None => menu,
    };
    (pages.into_iter().flatten())
        .fold(menu, |menu, (source, url)| {
            let label = format!("Abrir no {}", media::site(source).1);
            menu.item(
                MenuItem::new(label, IconName::ExternalLink)
                    .on_click(move |_, cx| cx.open_url(&url)),
            )
        })
        .separator()
        .item(
            MenuItem::new("Remover do catálogo", IconName::Trash)
                .on_click(move |window, cx| remove::<M>(id, window, cx)),
        )
}

/// Takes what the site it came from says of it now, such as how many episodes there are once it ends.
/// Where the user stands with it, what they wrote and the art they chose stay.
fn refresh<M: Media>(id: i64, window: &mut Window, cx: &mut App) {
    // What it is now: the menu was built before the last change came in.
    let Some(mine) = M::find(AppState::get(cx), id).map(|work| work.data().clone()) else {
        return;
    };
    save_media(
        M::KIND,
        id,
        window,
        cx,
        move |api| async move {
            let data = mine.fields();
            let mut found = M::look_up(api.clone(), data.on_sites()).await?;
            let total = M::total(&found);
            found.keep(&mine, total);
            // The art is chosen in the tab "Arte" of "Editar": what the site shows only fills what is
            // missing.
            let art = found.fields_mut();
            if data.cover_url.is_some() {
                *art.cover_url = data.cover_url.cloned();
            }
            if data.banner_url.is_some() {
                *art.banner_url = data.banner_url.cloned();
            }
            M::update(api, id, found).await
        },
        |result, window, cx| {
            if let Ok(updated) = result {
                toast::success("Dados atualizados", window, cx);
                AppState::global(cx).update(cx, |state, cx| state.apply(vec![updated.into()], cx));
            }
        },
    );
}

/// What a right click on a cover offers. `entry` is the time it was seen the cover is of.
pub fn tile_menu<M: Media>(id: i64, entry: Option<i64>, cx: &App) -> Menu {
    let state = AppState::get(cx);
    let Some(work) = M::find(state, id).cloned() else {
        return Menu::new();
    };
    let entry = entry.and_then(|entry| {
        (M::entries(&state.library).iter()).find(|other| M::seen(other).id == entry)
    });
    let mut menu =
        Menu::new()
            .min_w(px(220.))
            .submenu(IconName::Layers, "Situação", shelf_menu(&work));
    menu = media_count::menu_items(menu, M::KIND, id, cx);
    if let Some(entry) = entry {
        menu = menu.submenu(IconName::Star, "Nota", rating_menu::<M>(M::seen(entry)));
    }
    menu.separator()
        .item(
            MenuItem::new(
                format!("Marcar como {}", M::GROUP.done().0),
                IconName::CircleCheck,
            )
            .on_click(move |window, cx| WatchForm::open_new(&work, window, cx)),
        )
        .submenu(
            IconName::Settings,
            "Gerenciar",
            items::<M>(Menu::new().min_w(px(240.)), id, cx),
        )
}

/// Where one can stand, as in the dialog that adds, with the shelf it is on checked.
pub fn shelf_menu<M: Media>(work: &M) -> Menu {
    let (id, current) = (work.id(), work.data().shelf());
    let item = |shelf: MediaShelf| {
        let stand = stand::<M>(shelf);
        MenuItem::new(stand.label, stand.icon)
            .checked(current == shelf)
            .on_click(move |window, cx| put_on::<M>(id, shelf, window, cx))
    };
    // Not a shelf of its own but the record of having seen it, which has a form to save.
    let done = {
        let (stand, work) = (stand::<M>(MediaShelf::Done), work.clone());
        MenuItem::new(stand.label, stand.icon)
            .on_click(move |window, cx| WatchForm::open_new(&work, window, cx))
    };
    (MediaShelf::CHOSEN.into_iter())
        .fold(Menu::new().item(done), |menu, shelf| menu.item(item(shelf)))
        .separator()
        .item(item(MediaShelf::NoStatus))
}

/// The ratings one time can have. It changes that record because the user asked.
fn rating_menu<M: Media>(seen: Seen) -> Menu {
    let item = |rating: Option<u8>| {
        let label = rating.map_or("Sem nota".to_owned(), |r| format!("{r} de 10"));
        let icon = rating.map_or(IconName::CircleDashed, |_| IconName::Star);
        let (id, work) = (seen.id, seen.work);
        let record = Record {
            rating,
            ..seen.record()
        };
        MenuItem::new(label, icon)
            .checked(seen.rating == rating)
            .on_click(move |window, cx| {
                let record = record.clone();
                change(window, cx, "Nota atualizada", move |api| async move {
                    M::record(api, Some(id), work, record)
                        .await
                        .map(|edit| vec![edit])
                });
            })
    };
    (1..=10)
        .rev()
        .fold(Menu::new(), |menu, rating| menu.item(item(Some(rating))))
        .separator()
        .item(item(None))
}
