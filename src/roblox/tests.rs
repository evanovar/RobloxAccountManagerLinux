use super::*;
#[test]
fn matches_only_requested_completed_images() {
    let links = parse_urls(
        &[1, 2, 3],
        br#"{"data":[
    {"targetId":2,"imageUrl":"https://tr.rbxcdn.com/ok","state":"Completed"},
    {"targetId":3,"imageUrl":"https://tr.rbxcdn.com/bad","state":"Pending"},
    {"targetId":1,"imageUrl":"https://wrong.rbxcdn.com@example.org/bad","state":"Completed"},
    {"targetId":4,"imageUrl":"https://tr.rbxcdn.com/extra","state":"Completed"}]}"#,
    );
    assert_eq!(
        links,
        HashMap::from([(2, "https://tr.rbxcdn.com/ok".into())])
    );
    assert!(parse_urls(&[1], b"broken").is_empty());
}
