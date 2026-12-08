use serde::{Deserialize, Serialize};
use std::ops::Range;

use crate::api::search_error::SearchError;
use crate::bigwig::index::chr_tree::BigwigChrTree;
use crate::bigwig::index::header;
use crate::bigwig::index::total_summary::TotalSummary;
use crate::bigwig::index::util::{
    get_bigwig_detail_bytes, get_bigwig_header, get_data_count, get_total_summary, get_zoom_headers,
};
use crate::bigwig::index::zoom_header::ZoomHeader;
use crate::coordinate::Coordinate;
use crate::indexes::constants::DEFAULT_ZOOM_PIXELS;
use crate::stores::StoreService;

/// The index embedded at the start of a BigWig or BigBed file.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct BigwigIndex {
    /// Fixed-size file header.
    pub header: header::BigwigHeader,
    /// Zoom headers, ordered from coarsest to finest.
    pub zoom_headers: Vec<ZoomHeader>,
    /// Summary statistics over the whole file.
    pub total_summary: TotalSummary,
    /// Mapping between chromosome names and ids.
    pub chromosome_tree: BigwigChrTree,
    /// Number of data blocks in the file.
    pub data_count: u32,
    /// Path of the file the index was read from.
    pub file_path: String,
}

impl BigwigIndex {
    /// Reads the index from the file at `file_path`.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError::ReadError`] if the file cannot be read and
    /// [`SearchError::ParseError`] if the index is malformed.
    pub async fn new(store: &StoreService, file_path: &str) -> Result<BigwigIndex, SearchError> {
        let bigwig_header = get_bigwig_header(store, file_path).await?;
        let detail_bytes = get_bigwig_detail_bytes(store, &bigwig_header, file_path).await?;
        let zoom_headers = get_zoom_headers(&bigwig_header, &detail_bytes)?;
        let total_summary = get_total_summary(&bigwig_header, &detail_bytes)?;
        let chromosome_tree = BigwigChrTree::from_bytes(&detail_bytes, &bigwig_header)?;
        let data_count = get_data_count(&detail_bytes)?;

        Ok(BigwigIndex {
            header: bigwig_header,
            zoom_headers,
            total_summary,
            chromosome_tree,
            data_count,
            file_path: file_path.to_string(),
        })
    }

    /// Returns the coarsest zoom level whose reduction level is below the bases per pixel
    /// for `coords`, or `None` to use full-resolution data.
    pub fn get_zoom_header(&self, coords: &Coordinate) -> Option<ZoomHeader> {
        let reduction_level = (coords.get_length() as f32) / DEFAULT_ZOOM_PIXELS;
        self.zoom_headers
            .iter()
            .find(|zoom| zoom.matches(reduction_level))
            .cloned()
    }

    /// Returns the byte offset where `zoom_header`'s R-tree ends: the next zoom level's
    /// index offset, or the file size if it is the last.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError::ReadError`] if the file size cannot be read.
    pub async fn get_end_for_zoom_header(
        &self,
        store: &StoreService,
        zoom_header: &ZoomHeader,
        path_str: &str,
    ) -> Result<u64, SearchError> {
        match self.get_next_zoom_header(zoom_header) {
            Some(next) => Ok(next.index_offset),
            None => {
                Ok(store
                    .get_file_size(path_str)
                    .await
                    .map_err(|e| SearchError::ReadError {
                        path: path_str.to_string(),
                        source: e,
                    })?)
            }
        }
    }

    /// Returns the zoom header whose index follows `zoom_header`'s in the file, if any.
    pub fn get_next_zoom_header(&self, zoom_header: &ZoomHeader) -> Option<ZoomHeader> {
        let mut zoom_headers = self.zoom_headers.clone();
        zoom_headers.sort_by_key(|z| z.index_offset);
        let index = zoom_headers
            .iter()
            .position(|z| z.index_offset == zoom_header.index_offset);
        match index {
            Some(i) => zoom_headers.get(i + 1).cloned(),
            _ => None,
        }
    }

    /// Returns the byte offset where the full-resolution R-tree ends: the first zoom
    /// header's index offset, or the file size if there are no zoom levels.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError::ReadError`] if the file size cannot be read.
    pub async fn get_full_index_end(
        &self,
        store: &StoreService,
        path_str: &str,
    ) -> Result<u64, SearchError> {
        match self.zoom_headers.first() {
            Some(zoom) => Ok(zoom.index_offset),
            None => {
                Ok(store
                    .get_file_size(path_str)
                    .await
                    .map_err(|e| SearchError::ReadError {
                        path: path_str.to_string(),
                        source: e,
                    })?)
            }
        }
    }

    /// Fetches the bytes for each range in `ranges`, one buffer per range.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError::ReadError`] if any range cannot be read.
    pub async fn get_data(
        &self,
        store: &StoreService,
        ranges: &[Range<u64>],
        path_str: &str,
    ) -> Result<Vec<Vec<u8>>, SearchError> {
        store
            .get_ranges(path_str, ranges)
            .await
            .map_err(|e| SearchError::ReadError {
                path: path_str.to_string(),
                source: e,
            })
    }
}
