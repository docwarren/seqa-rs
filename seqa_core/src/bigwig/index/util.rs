use crate::api::parsing_error::ParsingError;
use crate::api::search_error::SearchError;
use crate::bigwig::index::chr_tree::BigwigChrTree;
use crate::bigwig::index::header::BigwigHeader;
use crate::bigwig::index::r_tree::overlaps::Overlaps;
use crate::bigwig::index::total_summary::TotalSummary;
use crate::bigwig::index::zoom_header::ZoomHeader;
use crate::bigwig::zoom_data::ZoomData;
use crate::coordinate::Coordinate;
use crate::indexes::constants::{BIGWIG_HEADER_SIZE, BIGWIG_ZOOM_HEADER_SIZE};
use crate::stores::StoreService;
use std::ops::Range;

/// Decodes every record in a decompressed zoom data block and keeps those that overlap `coord`.
///
/// A trailing fragment shorter than [`ZoomData::SIZE`] is ignored.
///
/// # Errors
///
/// Returns [`SearchError::ParseError`] if a record names a chromosome that is not in `chr_tree`.
pub fn decode_zoom_bytes(
    bytes: &[u8],
    chr_tree: &BigwigChrTree,
    coord: &Coordinate,
) -> Result<Vec<ZoomData>, SearchError> {
    let mut data_points = Vec::new();
    let mut offset = 0;
    let chromosome_id = chr_tree
        .get_chromosome_id(coord.get_chromosome())
        .unwrap_or(0);

    while offset + ZoomData::SIZE <= bytes.len() {
        let zoom_data = ZoomData::from_bytes(&bytes[offset..offset + ZoomData::SIZE], chr_tree)?;

        if zoom_data.overlaps(
            chromosome_id,
            chromosome_id,
            coord.get_begin(),
            coord.get_end(),
        ) {
            data_points.push(zoom_data);
        }
        offset += ZoomData::SIZE;
    }

    Ok(data_points)
}

/// Formats each record from [`decode_zoom_bytes`] as a tab-separated line.
///
/// # Errors
///
/// Returns the error from [`decode_zoom_bytes`].
pub fn get_zoom_strings(
    bytes: &[u8],
    chr_tree: &BigwigChrTree,
    coord: &Coordinate,
) -> Result<Vec<String>, SearchError> {
    Ok(decode_zoom_bytes(bytes, chr_tree, coord)?
        .iter()
        .map(|d| format!("{}", d))
        .collect())
}

fn get_bigwig_header_range() -> Range<u64> {
    Range {
        start: 0u64,
        end: BIGWIG_HEADER_SIZE,
    }
}

/// Reads and parses the fixed-size header at the start of a BigWig or BigBed file.
///
/// # Errors
///
/// Returns [`SearchError::ReadError`] if the bytes cannot be read and
/// [`SearchError::ParseError`] if they are too short.
pub async fn get_bigwig_header(
    store: &StoreService,
    path_str: &str,
) -> Result<BigwigHeader, SearchError> {
    let header_range = get_bigwig_header_range();
    let header_bytes =
        store
            .get_range(path_str, header_range)
            .await
            .map_err(|e| SearchError::ReadError {
                path: path_str.to_string(),
                source: e,
            })?;
    Ok(BigwigHeader::from_bytes(&header_bytes)?)
}

/// Reads everything from the start of the file up to and including the data count,
/// which holds the zoom headers, total summary and chromosome tree.
///
/// # Errors
///
/// Returns [`SearchError::ReadError`] if the bytes cannot be read.
pub async fn get_bigwig_detail_bytes(
    store: &StoreService,
    header: &BigwigHeader,
    path_str: &str,
) -> Result<Vec<u8>, SearchError> {
    let index_range = 0u64..header.full_data_offset + 4;
    store
        .get_range(path_str, index_range)
        .await
        .map_err(|e| SearchError::ReadError {
            path: path_str.to_string(),
            source: e,
        })
}

/// Parses the zoom headers that follow the file header, ordered from coarsest to finest.
///
/// # Errors
///
/// Returns [`ParsingError::InsufficientBytes`] if `index_bytes` ends before the last header.
pub fn get_zoom_headers(
    header: &BigwigHeader,
    index_bytes: &[u8],
) -> Result<Vec<ZoomHeader>, ParsingError> {
    if header.zoom_levels == 0 {
        return Ok(Vec::new());
    }

    let mut zoom_headers = Vec::with_capacity(header.zoom_levels as usize);
    let mut offset = BIGWIG_HEADER_SIZE as usize;

    for _ in 0usize..header.zoom_levels as usize {
        if offset + BIGWIG_ZOOM_HEADER_SIZE as usize > index_bytes.len() {
            return Err(ParsingError::InsufficientBytes);
        }

        let zoom_header = ZoomHeader::from_bytes(
            &index_bytes[offset..offset + BIGWIG_ZOOM_HEADER_SIZE as usize],
        )?;
        zoom_headers.push(zoom_header);
        offset += BIGWIG_ZOOM_HEADER_SIZE as usize;
    }
    zoom_headers.sort_by_key(|z| z.reduction_level);
    zoom_headers.reverse();

    Ok(zoom_headers)
}

/// Parses the total summary, which sits between its offset and the chromosome tree.
///
/// # Errors
///
/// Returns the error from [`TotalSummary::from_bytes`].
///
/// # Panics
///
/// Panics if the header offsets fall outside `index_bytes`.
pub fn get_total_summary(
    header: &BigwigHeader,
    index_bytes: &[u8],
) -> Result<TotalSummary, ParsingError> {
    let begin = header.total_summary_offset as usize;
    let end = header.chromosome_tree_offset as usize;

    TotalSummary::from_bytes(&index_bytes[begin..end])
}

/// Reads the data-block count from the last four bytes of `index_bytes`.
///
/// # Errors
///
/// Returns [`ParsingError::InsufficientBytes`] if `index_bytes` is shorter than four bytes.
pub fn get_data_count(index_bytes: &[u8]) -> Result<u32, ParsingError> {
    if index_bytes.len() < 4 {
        return Err(ParsingError::InsufficientBytes);
    }
    let range = Range {
        start: index_bytes.len() - 4,
        end: index_bytes.len(),
    };

    let data_count = u32::from_le_bytes(index_bytes[range].try_into()?);
    Ok(data_count)
}
