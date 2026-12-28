//! What is new among the anime: an episode of one being watched, the first of one the user means to
//! watch, and what goes on from one they watched. What each was like when last seen is kept in a file,
//! as `wish_news.rs` keeps the wishes: each thing is told once, and what the app sees for the first
//! time is only noted.

use std::{collections::BTreeMap, fs, path::PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uroboros_shared::{Anime, AnimeStatus, MediaKind, MediaStage, Sequel};

use crate::{
    api::OnSites,
    config,
    news::{News, Told, What},
    state::AppState,
    toast::Cover,
    views::{
        media::{self, Input as _, toast_cover},
        tiles::Opens,
    },
    widgets::Shape,
};

const FILE: &str = "anime.json";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimeNews {
    /// By the anime of the catalogue being watched or to be watched.
    episodes: BTreeMap<i64, Aired>,
    /// What goes on from each anime the user watched, by its id on AniList.
    sequels: BTreeMap<i64, BTreeMap<i64, Continued>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Aired {
    /// How many episodes, when last seen.
    count: u32,
    #[serde(default)]
    told: Option<Told>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Continued {
    is_out: bool,
    #[serde(default)]
    told: Option<Told>,
}

/// An anime of the catalogue as it is now.
#[derive(Debug, Clone, Default, PartialEq)]
struct Look {
    id: i64,
    /// The user waits for its episodes: they watch it, or mean to.
    is_awaited: bool,
    /// None when they do not, or nobody said yet how many aired.
    episodes: Option<Episodes>,
    /// None when the user did not watch it, or AniList did not answer.
    sequels: Option<Vec<Next>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Episodes {
    aired: u32,
    watched: u32,
    /// Not begun: only its premiere matters.
    is_planned: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Next {
    id: i64,
    is_out: bool,
    /// In the catalogue already.
    is_mine: bool,
}

impl AnimeNews {
    pub fn load() -> Self {
        file()
            .and_then(|path| fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// As the config: a few kilobytes, written only when they change.
    pub fn save(&self) {
        let written = serde_json::to_vec(self)
            .map_err(anyhow::Error::from)
            .and_then(|bytes| match file() {
                Some(path) => config::write_whole(&path, &bytes),
                None => Ok(()),
            });
        if let Err(error) = written {
            tracing::warn!("cannot save what is new in the anime: {error:#}");
        }
    }

    /// Takes the anime as they are now, and gives the keys of what the user was not told. With
    /// `is_quiet`, everything is noted and nothing is new.
    pub fn look(&mut self, state: &AppState, is_quiet: bool) -> Vec<String> {
        let now = Utc::now();
        let looks: Vec<Look> = (state.library.anime.iter())
            .map(|anime| look(anime, state, now))
            .collect();
        let fresh = self.note(&looks, now);
        if is_quiet {
            self.forget();
            return Vec::new();
        }
        fresh
    }

    fn note(&mut self, looks: &[Look], now: DateTime<Utc>) -> Vec<String> {
        let mut fresh = Vec::new();
        for look in looks {
            if let Some(episodes) = look.episodes {
                let Episodes { aired, watched, .. } = episodes;
                let known = self.episodes.entry(look.id).or_insert(Aired {
                    count: aired,
                    told: None,
                });
                let is_next = match episodes.is_planned {
                    true => known.count == 0,
                    false => true,
                };
                if aired > known.count && aired > watched && is_next {
                    known.told = Some(Told::now(now));
                    fresh.push(episode_key(look.id));
                }
                // Watched since, it is no news.
                known.told = (known.told).filter(|told| aired > watched && !told.is_old(now));
                known.count = aired;
            }
            if let Some(sequels) = &look.sequels {
                let is_first_look = !self.sequels.contains_key(&look.id);
                let known = self.sequels.entry(look.id).or_default();
                for next in sequels {
                    let before = known.get(&next.id).copied();
                    let is_news = match before {
                        None => !is_first_look,
                        Some(before) => next.is_out && !before.is_out,
                    };
                    let mut told = before.and_then(|before| before.told);
                    if is_news && !next.is_mine {
                        told = Some(Told::now(now));
                        fresh.push(sequel_key(next.id));
                    }
                    known.insert(
                        next.id,
                        Continued {
                            is_out: next.is_out,
                            told: told.filter(|told| !next.is_mine && !told.is_old(now)),
                        },
                    );
                }
                known.retain(|id, _| sequels.iter().any(|next| next.id == *id));
            }
        }
        // Only what left the catalogue: AniList may have failed to answer for the others.
        (self.episodes).retain(|id, _| looks.iter().any(|look| look.id == *id));
        (self.sequels).retain(|id, _| looks.iter().any(|look| look.id == *id));
        // Dropped or paused, its episodes are not waited for.
        for look in looks.iter().filter(|look| !look.is_awaited) {
            if let Some(known) = self.episodes.get_mut(&look.id) {
                known.told = None;
            }
        }
        fresh
    }

    fn told(&self) -> impl Iterator<Item = &Told> {
        let episodes = (self.episodes.values()).filter_map(|aired| aired.told.as_ref());
        let sequels = (self.sequels.values().flat_map(BTreeMap::values))
            .filter_map(|sequel| sequel.told.as_ref());
        episodes.chain(sequels)
    }

    /// The user has not seen something of it.
    pub fn has_unseen(&self) -> bool {
        self.told().any(|told| told.is_new)
    }

    /// Everything told that still holds, the latest first.
    pub fn list(&self, state: &AppState) -> Vec<News> {
        let episodes = self.episodes.iter().filter_map(|(id, aired)| {
            let told = aired.told?;
            let anime = state.anime(*id)?;
            Some(News {
                key: episode_key(*id),
                title: anime.data.title.clone(),
                what: match anime.data.status {
                    Some(AnimeStatus::Planning) => What::Premiere,
                    _ => What::Episode {
                        number: aired.count,
                    },
                },
                told,
                opens: Opens::Media(MediaKind::Anime, *id),
                cover: toast_cover(&anime.data.fields()),
            })
        });
        let mut news: Vec<News> = episodes.collect();
        for (parent, sequels) in &self.sequels {
            let Some(outlook) = state.outlooks.get(parent) else {
                continue;
            };
            for (id, continued) in sequels {
                let key = sequel_key(*id);
                let sequel = (outlook.sequels.iter()).find(|sequel| sequel.anilist_id == *id);
                // Two anime may be continued by the same one.
                let (Some(told), Some(sequel), false) = (
                    continued.told,
                    sequel,
                    news.iter().any(|news| news.key == key),
                ) else {
                    continue;
                };
                news.push(News {
                    key,
                    title: sequel.title.clone(),
                    what: What::Sequel {
                        is_out: continued.is_out,
                    },
                    told,
                    // It has no page yet: the one it goes on from offers it.
                    opens: Opens::Media(MediaKind::Anime, *parent),
                    cover: sequel_cover(sequel),
                });
            }
        }
        news.sort_by_key(|news| std::cmp::Reverse(news.told.at));
        news
    }

    /// The user saw everything told until now.
    pub fn see_all(&mut self) {
        let episodes = self.episodes.values_mut().map(|aired| &mut aired.told);
        let sequels = (self.sequels.values_mut())
            .flat_map(BTreeMap::values_mut)
            .map(|sequel| &mut sequel.told);
        for told in episodes.chain(sequels).flatten() {
            told.is_new = false;
        }
    }

    /// Nothing is told anymore, but what was noted stays: the user does not want to hear of it.
    pub fn forget(&mut self) {
        (self.episodes.values_mut()).for_each(|aired| aired.told = None);
        (self.sequels.values_mut())
            .flat_map(BTreeMap::values_mut)
            .for_each(|sequel| sequel.told = None);
    }
}

fn look(anime: &Anime, state: &AppState, now: DateTime<Utc>) -> Look {
    let status = anime.data.status;
    let is_watched = status == Some(AnimeStatus::Watching);
    let is_planned = status == Some(AnimeStatus::Planning);
    let nothing = Look {
        id: anime.id,
        is_awaited: is_watched || is_planned,
        ..Look::default()
    };
    let Some(outlook) = state.outlooks.get(&anime.id) else {
        return nothing;
    };
    let episodes = (nothing.is_awaited)
        .then(|| outlook.aired_by(now))
        .flatten()
        .map(|aired| Episodes {
            aired,
            watched: anime.data.progress,
            is_planned,
        });
    let has_seen = is_watched || state.watches_of(anime.id).next().is_some();
    let sequels = has_seen.then(|| {
        (outlook.sequels.iter())
            .map(|sequel| Next {
                id: sequel.anilist_id,
                is_out: sequel.stage != MediaStage::Announced,
                is_mine: mine(sequel, state).is_some(),
            })
            .collect()
    });
    Look {
        episodes,
        sequels,
        ..nothing
    }
}

/// The anime of the catalogue that `sequel` is, which may have been added from MyAnimeList.
pub fn mine<'s>(sequel: &Sequel, state: &'s AppState) -> Option<&'s Anime> {
    let on = OnSites {
        anilist_id: Some(sequel.anilist_id),
        mal_id: sequel.mal_id,
        ..OnSites::default()
    };
    media::known(state, on)
}

/// Its cover, for the toasts and the notices about it.
pub fn sequel_cover(sequel: &Sequel) -> Cover {
    Cover {
        title: sequel.title.clone().into(),
        url: sequel.cover_url.clone(),
        explicit: sequel.cover_explicit,
        shape: Shape::Poster,
    }
}

fn episode_key(id: i64) -> String {
    format!("episode:{id}")
}

fn sequel_key(anilist_id: i64) -> String {
    format!("sequel:{anilist_id}")
}

fn file() -> Option<PathBuf> {
    Some(config::data_dir()?.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: DateTime<Utc> = DateTime::UNIX_EPOCH;

    fn episodes(aired: u32, watched: u32) -> Look {
        Look {
            id: 1,
            is_awaited: true,
            episodes: Some(Episodes {
                aired,
                watched,
                is_planned: false,
            }),
            sequels: None,
        }
    }

    fn planned(aired: u32) -> Look {
        Look {
            id: 1,
            is_awaited: true,
            episodes: Some(Episodes {
                aired,
                watched: 0,
                is_planned: true,
            }),
            sequels: None,
        }
    }

    fn continued(sequels: &[(i64, bool, bool)]) -> Look {
        let sequels = sequels.iter().map(|&(id, is_out, is_mine)| Next {
            id,
            is_out,
            is_mine,
        });
        Look {
            id: 1,
            is_awaited: false,
            episodes: None,
            sequels: Some(sequels.collect()),
        }
    }

    #[test]
    fn an_episode_is_told_once_until_it_is_watched() {
        let mut news = AnimeNews::default();
        // Behind when first seen: the user knows.
        assert!(news.note(&[episodes(7, 5)], NOW).is_empty());
        assert_eq!(news.note(&[episodes(8, 5)], NOW), ["episode:1"]);
        assert!(news.note(&[episodes(8, 7)], NOW).is_empty());
        assert!(news.has_unseen());
        news.see_all();
        assert!(!news.has_unseen());
        assert!(news.episodes[&1].told.is_some());
        news.note(&[episodes(8, 8)], NOW);
        assert!(news.episodes[&1].told.is_none());
        // Counted before AniList said so, it is no news either.
        assert!(news.note(&[episodes(9, 9)], NOW).is_empty());
    }

    #[test]
    fn one_to_be_watched_tells_only_its_premiere() {
        let mut news = AnimeNews::default();
        assert!(news.note(&[planned(0)], NOW).is_empty());
        assert_eq!(news.note(&[planned(1)], NOW), ["episode:1"]);
        assert!(news.note(&[planned(2)], NOW).is_empty());
        // Given up.
        let dropped = Look {
            id: 1,
            ..Look::default()
        };
        news.note(&[dropped], NOW);
        assert!(!news.has_unseen());
        news.note(&[], NOW);
        assert_eq!(news, AnimeNews::default());
    }

    #[test]
    fn what_continues_an_anime_is_told_when_announced_and_when_it_premieres() {
        let mut news = AnimeNews::default();
        // There when the anime was first seen as watched.
        assert!(
            news.note(&[continued(&[(2, false, false)])], NOW)
                .is_empty()
        );
        let both = [(2, false, false), (3, false, false)];
        assert_eq!(news.note(&[continued(&both)], NOW), ["sequel:3"]);
        let out = [(2, true, false), (3, false, false)];
        assert_eq!(news.note(&[continued(&out)], NOW), ["sequel:2"]);
        // In the catalogue, it speaks for itself.
        news.note(&[continued(&[(2, true, true), (3, false, true)])], NOW);
        assert!(!news.has_unseen());
        assert!(
            news.note(&[continued(&[(2, true, true), (3, true, true)])], NOW)
                .is_empty()
        );
    }

    #[test]
    fn an_answer_that_did_not_come_forgets_nothing() {
        let mut news = AnimeNews::default();
        news.note(&[continued(&[])], NOW);
        let unanswered = Look {
            id: 1,
            ..Look::default()
        };
        assert!(news.note(&[unanswered], NOW).is_empty());
        // As when the app opens, before AniList answers.
        news.note(&[episodes(7, 5)], NOW);
        news.note(&[episodes(8, 5)], NOW);
        let opening = Look {
            id: 1,
            is_awaited: true,
            ..Look::default()
        };
        news.note(&[opening], NOW);
        assert!(news.has_unseen());
        assert_eq!(
            news.note(&[continued(&[(2, false, false)])], NOW),
            ["sequel:2"]
        );
    }

    #[test]
    fn old_news_goes_away_unseen() {
        let mut news = AnimeNews::default();
        news.note(&[episodes(7, 5)], NOW);
        news.note(&[episodes(8, 5)], NOW);
        news.note(&[episodes(8, 5)], NOW + chrono::TimeDelta::days(31));
        assert!(!news.has_unseen());
    }
}
