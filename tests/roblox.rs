use evanovar_ram::roblox::{download, headshots, username};

#[test]
#[ignore = "uses the public Roblox thumbnail service"]
fn public_headshots() {
    let links = headshots(&[1, 156]);
    for id in [1, 156] {
        let data = download(&links[&id]).unwrap();
        assert!(data.starts_with(b"\x89PNG"));
        assert_eq!(&data[16..24], &[0, 0, 0, 100, 0, 0, 0, 100]);
    }
    assert!(username(1).is_some());
}
