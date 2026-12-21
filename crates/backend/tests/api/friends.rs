//! What the friends on Steam and PlayStation own and are doing.

use super::*;

#[tokio::test]
async fn tells_which_friends_own_a_game_and_skips_private_profiles() {
    let app = TestApp::new().await;
    app.mock(
        "GET",
        "/steam_api/ISteamUser/GetFriendList/v1/",
        json!({ "friendslist": { "friends": [
            { "steamid": "1" }, { "steamid": "2" }, { "steamid": "3" }, { "steamid": "4" }
        ] } }),
    )
    .await;
    for (id, reply, status) in [
        (
            "1",
            json!({ "response": { "game_count": 2, "games": [
                { "appid": 10, "playtime_forever": 90 }, { "appid": 30, "playtime_forever": 5 }
            ] } }),
            200,
        ),
        // A profile that hides its games.
        ("2", json!({ "response": {} }), 200),
        (
            "3",
            json!({ "response": { "games": [{ "appid": 10, "playtime_forever": 600 }] } }),
            200,
        ),
        ("4", json!({}), 500),
    ] {
        Mock::given(method("GET"))
            .and(path("/steam_api/IPlayerService/GetOwnedGames/v1/"))
            .and(query_param("steamid", id))
            .respond_with(ResponseTemplate::new(status).set_body_json(reply))
            // Read once, then kept in memory; the one that failed is asked again.
            .expect(if status == 200 { 1 } else { 3 })
            .mount(&app.providers)
            .await;
    }
    Mock::given(method("GET"))
        .and(path("/steam_api/ISteamUser/GetPlayerSummaries/v2/"))
        .and(query_param("steamids", "1,3"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "response": { "players": [
                { "steamid": "1", "personaname": "Ana" },
                { "steamid": "3", "personaname": "Caio", "avatarfull": "https://a/c.jpg" }
            ] } })),
        )
        .mount(&app.providers)
        .await;
    Mock::given(method("GET"))
        .and(path("/steam_api/ISteamUser/GetPlayerSummaries/v2/"))
        .and(query_param("steamids", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({ "response": { "players": [{ "steamid": "1", "personaname": "Ana" }] } }),
        ))
        .mount(&app.providers)
        .await;

    let owners: Vec<FriendOwner> = app
        .ok(Method::GET, "/api/steam/apps/10/friends", Value::Null)
        .await;
    let owners: Vec<(&str, i64)> = owners
        .iter()
        .map(|owner| (owner.name.as_str(), owner.playtime_minutes))
        .collect();
    assert_eq!(owners, [("Caio", 600), ("Ana", 90)]);
    let owners: Vec<FriendOwner> = app
        .ok(Method::GET, "/api/steam/apps/30/friends", Value::Null)
        .await;
    assert_eq!(owners.len(), 1);
    let none: Vec<FriendOwner> = app
        .ok(Method::GET, "/api/steam/apps/99/friends", Value::Null)
        .await;
    assert!(none.is_empty());
}

#[tokio::test]
async fn shows_what_the_friends_are_doing() {
    let app = TestApp::new().await;
    app.mock_psn().await;
    app.mock(
        "GET",
        "/steam_api/ISteamUser/GetFriendList/v1/",
        json!({ "friendslist": { "friends": [
            { "steamid": "1" }, { "steamid": "2" }, { "steamid": "3" }
        ] } }),
    )
    .await;
    Mock::given(method("GET"))
        .and(path("/steam_api/ISteamUser/GetPlayerSummaries/v2/"))
        .and(query_param("steamids", "1,2,3"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "response": { "players": [
                { "steamid": "1", "personaname": "Ana", "personastate": 1,
                  "gameextrainfo": "Space Courier", "gameid": "20" },
                { "steamid": "2", "personaname": "Bia", "personastate": 3 },
                { "steamid": "3", "personaname": "Caio", "personastate": 0,
                  "lastlogoff": 1700000000 }
            ] } })),
        )
        .expect(1)
        .mount(&app.providers)
        .await;
    app.mock(
        "GET",
        "/psn_api/userProfile/v1/internal/users/me/friends",
        json!({ "friends": ["10", "11"], "totalItemCount": 2 }),
    )
    .await;
    Mock::given(method("GET"))
        .and(path(
            "/psn_api/userProfile/v2/internal/users/basicPresences",
        ))
        .and(query_param("accountIds", "10,11"))
        .and(has_header("authorization", "Bearer jwt"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "basicPresences": [
                { "accountId": "10", "availability": "unavailable",
                  "primaryPlatformInfo": { "onlineStatus": "offline", "platform": "PS4",
                                           "lastOnlineDate": "2025-04-06T18:36:00.377Z" } },
                { "accountId": "11", "availability": "availableToPlay",
                  "primaryPlatformInfo": { "onlineStatus": "online", "platform": "ps5" },
                  "gameTitleInfoList": [{ "npTitleId": "CUSA1_00", "titleName": "Rust" }] }
            ] })),
        )
        .mount(&app.providers)
        .await;
    for (id, name) in [("10", "davi_psn"), ("11", "eva_psn")] {
        app.mock(
            "GET",
            &format!("/psn_api/userProfile/v1/internal/users/{id}/profiles"),
            json!({ "onlineId": name, "avatars": [] }),
        )
        .await;
    }

    let uri = "/api/accounts/friends";
    let accounts: Vec<AccountFriends> = app.ok(Method::GET, uri, Value::Null).await;
    let [steam, playstation] = &accounts[..] else {
        panic!("two accounts: {accounts:?}");
    };
    assert_eq!((&steam.problem, &playstation.problem), (&None, &None));
    let doing = |account: &AccountFriends| -> Vec<(String, Presence, Option<String>)> {
        let friends = account.friends.iter().cloned();
        friends
            .map(|f| (f.name, f.presence, f.game.map(|game| game.name)))
            .collect()
    };
    assert_eq!(
        doing(steam),
        [
            ("Ana".into(), Presence::Online, Some("Space Courier".into())),
            ("Bia".into(), Presence::Away, None),
            ("Caio".into(), Presence::Offline, None),
        ]
    );
    let game = steam.friends[0].game.as_ref().unwrap();
    assert_eq!(game.steam_app_id, Some(20));
    assert!(steam.friends[2].last_seen.is_some());
    assert_eq!(
        doing(playstation),
        [
            ("eva_psn".into(), Presence::Online, Some("Rust".into())),
            ("davi_psn".into(), Presence::Offline, None),
        ]
    );
    assert_eq!(playstation.friends[0].system.as_deref(), Some("PS5"));

    // Kept for a while: Steam is asked once.
    let again: Vec<AccountFriends> = app.ok(Method::GET, uri, Value::Null).await;
    assert_eq!(again, accounts);
}

#[tokio::test]
async fn tells_which_playstation_friends_played_a_game() {
    let app = TestApp::new().await;
    app.mock_psn().await;
    app.mock(
        "GET",
        "/psn_api/userProfile/v1/internal/users/me/friends",
        json!({ "friends": ["10", "11", "12"], "totalItemCount": 3 }),
    )
    .await;
    // 10 got far, 11 never played it, and 12 does not show its trophies.
    for (id, reply) in [
        (
            "10",
            json!({ "titles": [{ "npTitleId": "PPSA1_00",
            "trophyTitles": [{ "npCommunicationId": "NPWR1_00", "progress": 64 }] }] }),
        ),
        (
            "11",
            json!({ "titles": [{ "npTitleId": "PPSA1_00", "trophyTitles": [] }] }),
        ),
    ] {
        Mock::given(method("GET"))
            .and(path(format!(
                "/psn_api/trophy/v1/users/{id}/titles/trophyTitles"
            )))
            .and(query_param("npTitleIds", "PPSA1_00"))
            .respond_with(ResponseTemplate::new(200).set_body_json(reply))
            .expect(1)
            .mount(&app.providers)
            .await;
    }
    Mock::given(method("GET"))
        .and(path("/psn_api/trophy/v1/users/12/titles/trophyTitles"))
        .respond_with(ResponseTemplate::new(403))
        .mount(&app.providers)
        .await;
    app.mock(
        "GET",
        "/psn_api/userProfile/v1/internal/users/10/profiles",
        json!({ "onlineId": "davi_psn", "avatars": [] }),
    )
    .await;

    let uri = "/api/playstation/titles/PPSA1_00/friends";
    let friends: Vec<FriendOwner> = app.ok(Method::GET, uri, Value::Null).await;
    let found: Vec<(&str, Platform, Option<u8>)> = friends
        .iter()
        .map(|friend| {
            (
                friend.name.as_str(),
                friend.platform,
                friend.trophy_progress,
            )
        })
        .collect();
    assert_eq!(found, [("davi_psn", Platform::Playstation, Some(64))]);

    // Kept for a while: each friend is asked once.
    let again: Vec<FriendOwner> = app.ok(Method::GET, uri, Value::Null).await;
    assert_eq!(again, friends);
}

#[tokio::test]
async fn asks_playstation_about_a_limited_number_of_friends() {
    let app = TestApp::new().await;
    app.mock_psn().await;
    let ids: Vec<String> = (1000..1160).map(|id| id.to_string()).collect();
    app.mock(
        "GET",
        "/psn_api/userProfile/v1/internal/users/me/friends",
        json!({ "friends": ids, "totalItemCount": ids.len() }),
    )
    .await;
    Mock::given(method("GET"))
        .and(wiremock::matchers::path_regex(
            "^/psn_api/trophy/v1/users/1[0-9]{3}/titles/trophyTitles$",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "titles": [] })))
        .expect(150)
        .mount(&app.providers)
        .await;

    // Sony blocks who asks too much: the second game finds no room left.
    for title in ["PPSA1_00", "PPSA2_00"] {
        let uri = format!("/api/playstation/titles/{title}/friends");
        let friends: Vec<FriendOwner> = app.ok(Method::GET, &uri, Value::Null).await;
        assert!(friends.is_empty());
    }
}

#[tokio::test]
async fn says_why_the_friends_of_an_account_are_missing() {
    let app = TestApp::new().await;
    Mock::given(method("GET"))
        .and(path("/steam_api/ISteamUser/GetFriendList/v1/"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&app.providers)
        .await;
    Mock::given(method("GET"))
        .and(path("/psn_auth/authorize"))
        .respond_with(ResponseTemplate::new(302).insert_header(
            "location",
            "com.scee.psxandroid.scecompcall://redirect/?error=login_required",
        ))
        .mount(&app.providers)
        .await;
    let accounts: Vec<AccountFriends> = app
        .ok(Method::GET, "/api/accounts/friends", Value::Null)
        .await;
    let problems: Vec<_> = accounts.into_iter().map(|a| a.problem).collect();
    assert_eq!(
        problems,
        [
            Some(FriendsProblem::PrivateList),
            Some(FriendsProblem::Expired)
        ]
    );
}
