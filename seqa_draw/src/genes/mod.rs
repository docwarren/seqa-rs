use seqa_core::BigwigIndex;
use seqa_core::api::search_error::SearchError;
use seqa_core::bigwig::bigbed_search::fetch_data;
use seqa_core::coordinate::Coordinate;
use seqa_core::stores::StoreService;

pub struct Transcript {
    transcript: Vec<f32>,
    exons: Vec<Vec<f32>>,
    cds: Vec<Vec<f32>>,
}

pub async fn search(
    service: &StoreService,
    file: &str,
    coordinates: &[Coordinate],
) -> Result<Vec<Transcript>, SearchError> {
    let index = BigwigIndex::new(service, file).await?;
    let data = fetch_data(&service, coordinates, &index).await?;

    Ok(vec![])
}
