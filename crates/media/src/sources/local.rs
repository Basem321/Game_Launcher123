use crate::models::MediaResult;

pub fn build_local_fallback(raw_name: &str) -> MediaResult {
    MediaResult {
        title: raw_name.to_owned(),
        source: String::from("Local"),
        genre: String::from("Game"),
        image_source: String::from("Local fallback"),
        video_source: String::from("none"),
        dominant_color: String::from("#191624"),
        ..Default::default()
    }
}
