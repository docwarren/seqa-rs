use thiserror::Error;
use seqa_core::api::search_error::SearchError;
use seqa_core::BigwigIndex;
use seqa_core::coordinate::Coordinate;
use seqa_core::stores::StoreService;
use seqa_core::bigwig::bigbed_search::fetch_data;
use seqa_core::bigwig::bigwig_search::{decompress_if_compressed, get_data_lines, BigWigIndexData};

pub struct Transcript {
    transcript: Vec<f32>,
    exons: Vec<Vec<f32>>,
    cds: Vec<Vec<f32>>,
}

pub fn get_is_zoom(coordinates: &[Coordinate], index_data: &BigWigIndexData) -> Vec<(usize, bool)> {
    let mut lines = Vec::new();
    for (i, coord) in coordinates.iter().enumerate() {
        let is_zoom = index_data.zoom_headers[i].is_some();
        lines.push((i, is_zoom));
    }
    lines
}

pub async fn search(service: &StoreService, file: &str, coordinates: &[Coordinate]) -> Result<Vec<Transcript>, SearchError> {
    let index = BigwigIndex::new(service, file).await?;
    let is_compressed = index.header.is_compressed();
    let (data, index_data) = fetch_data(service, coordinates, &index).await?;
    let decompressed_data = decompress_if_compressed(data, &coordinates, &index_data, is_compressed)?;
    let zooms = get_is_zoom(&coordinates, &index_data);
    
    Ok(vec!())
}