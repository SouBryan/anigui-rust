use super::*;

#[test]
fn mal_url_points_at_the_right_section_of_the_site() {
    assert_eq!(mal_url(false, 1519), "https://myanimelist.net/anime/1519");
    assert_eq!(mal_url(true, 37755), "https://myanimelist.net/manga/37755");
}
