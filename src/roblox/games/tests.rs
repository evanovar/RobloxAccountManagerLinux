use super::*;
use serde_json::json;

#[test]
fn filters_search_and_keeps_cursor() {
    let game = json!({"universeId":"12","rootPlaceId":23,"name":"  Test "});
    let data = json!({"searchResults":[{"contentGroupType":"User"},{"contentGroupType":"Game","contents":[game,game,{}]}],"nextPageToken":"abc"});
    let pages = parse(&data, false).unwrap();
    assert_eq!(pages[0].games.len(), 1);
    assert_eq!(pages[0].games[0].title, "Test");
    assert_eq!(pages[0].next, "abc");
}

#[test]
fn splits_popular_games() {
    let games: Vec<_> = (1..=41)
        .map(|n| json!({"universeId":n,"rootPlaceId":n,"name":"Game"}))
        .collect();
    let pages=parse(&json!({"sorts":[{"contentType":"Games","games":[]},{"contentType":"Games","sortId":"top-playing-now","games":games}]}),true).unwrap();
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[1].games[0].place, 41);
}
