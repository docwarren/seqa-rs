// Copyright 2026 Seqa23
//
// Author: Andrew Warren
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.
use crate::api::parsing_error::ParsingError;
use crate::api::search_error::SearchError;
use crate::api::search_options::SearchOptions;
use crate::api::search_result::SearchResult;
use crate::bigwig::bigbed_search::get_bb_data_strings;
use crate::bigwig::bigwig_data::{BigwigData, DataPoint};
use crate::bigwig::bigwig_header::BigWigHeader;
use crate::bigwig::index::bigwig_index::BigwigIndex;
use crate::bigwig::index::chr_tree::BigwigChrTree;
use crate::bigwig::index::r_tree::RTree;
use crate::bigwig::index::r_tree::overlaps::Overlaps;
use crate::bigwig::index::r_tree::r_tree_leaf::RTreeLeaf;
use crate::bigwig::index::util::get_zoom_strings;
use crate::bigwig::index::zoom_header::ZoomHeader;
use crate::codecs::codec_error::CodecError;
use crate::codecs::decompress_auto;
use crate::coordinate::Coordinate;
use crate::stores::StoreService;
use std::ops::Range;

/// Little-endian magic number at the start of a BigBed file.
pub const BIGBED_MAGIC: u32 = 0x8789F2EB;
/// Little-endian magic number at the start of a BigWig file.
pub const BIGWIG_MAGIC: u32 = 0x888FFC26;

/// Kind of record held in the data blocks read for one coordinate.
pub enum BigIndexDataType {
    /// BigWig sections of data points.
    BigWig,
    /// BigBed BED records.
    BigBed,
    /// Zoom-level summary records, from either file type.
    ZoomData,
}

/// Decodes every section in a decompressed BigWig data block and keeps the data points
/// that overlap `coord`.
///
/// # Errors
///
/// Returns [`SearchError::ParseError`] if a section is truncated or names a chromosome
/// that is not in `chr_tree`.
pub fn decode_bw_data(
    bytes: &[u8],
    chr_tree: &BigwigChrTree,
    coord: &Coordinate,
) -> Result<Vec<DataPoint>, SearchError> {
    let mut data_points = Vec::new();
    let mut offset = 0;
    let chrom_id = chr_tree
        .get_chromosome_id(coord.get_chromosome())
        .unwrap_or(0);

    while offset < bytes.len() {
        let bigwig_data = BigwigData::from_bytes(&bytes[offset..], chr_tree)?;

        offset += bigwig_data.size;
        for data_point in bigwig_data.data {
            if data_point.overlaps(chrom_id, chrom_id, coord.get_begin(), coord.get_end()) {
                data_points.push(data_point);
            }
        }
    }

    Ok(data_points)
}

/// Formats each data point from [`decode_bw_data`] as a tab-separated line.
///
/// # Errors
///
/// Returns the error from [`decode_bw_data`].
pub fn get_bw_data_strings(
    bytes: &[u8],
    chr_tree: &BigwigChrTree,
    coord: &Coordinate,
) -> Result<Vec<String>, SearchError> {
    Ok(decode_bw_data(bytes, chr_tree, coord)?
        .iter()
        .map(|d| format!("{}", d))
        .collect())
}

/// Formats the decompressed blocks for each coordinate as text lines.
///
/// The record type is chosen per coordinate by [`get_data_type`]: zoom summaries when the
/// coordinate used a zoom level, otherwise BigWig data points or BigBed records according
/// to the file's magic number.  The result has one entry per coordinate, in order.
///
/// # Errors
///
/// Returns [`SearchError::ParseError`] if the magic number is unknown or a block is malformed.
pub fn get_lines(
    coordinates: &[Coordinate],
    index_data: &BigWigIndexData,
    chr_tree: &BigwigChrTree,
    decompressed_data: &[Vec<Vec<u8>>],
) -> Result<Vec<Vec<String>>, SearchError> {
    let mut lines: Vec<Vec<String>> = Vec::new();
    for (i, coord) in coordinates.iter().enumerate() {
        let data_type = get_data_type(index_data, index_data.zoom_headers[i].is_some())?;
        let bytes = &decompressed_data[i];
        let new_lines = data_to_strings(bytes, chr_tree, coord, data_type)?;
        lines.push(new_lines);
    }
    Ok(lines)
}

/// Picks the record type for a coordinate's data blocks.
///
/// # Errors
///
/// Returns [`ParsingError::FormatError`] if `is_zoom` is false and the magic number is
/// neither [`BIGWIG_MAGIC`] nor [`BIGBED_MAGIC`].
pub fn get_data_type(
    index_data: &BigWigIndexData,
    is_zoom: bool,
) -> Result<BigIndexDataType, ParsingError> {
    if is_zoom {
        Ok(BigIndexDataType::ZoomData)
    } else if index_data.magic == BIGWIG_MAGIC {
        Ok(BigIndexDataType::BigWig)
    } else if index_data.magic == BIGBED_MAGIC {
        Ok(BigIndexDataType::BigBed)
    } else {
        Err(ParsingError::FormatError(
            "Invalid magic string".to_string(),
        ))
    }
}

fn data_to_strings(
    bytes: &[Vec<u8>],
    chr_tree: &BigwigChrTree,
    coord: &Coordinate,
    data_type: BigIndexDataType,
) -> Result<Vec<String>, SearchError> {
    match data_type {
        BigIndexDataType::ZoomData => data_to_zoom_strings(bytes, chr_tree, coord),
        BigIndexDataType::BigWig => data_to_bw_strings(bytes, chr_tree, coord),
        BigIndexDataType::BigBed => data_to_bb_strings(bytes, chr_tree, coord),
    }
}
fn data_to_zoom_strings(
    bytes: &[Vec<u8>],
    chr_tree: &BigwigChrTree,
    coordinate: &Coordinate,
) -> Result<Vec<String>, SearchError> {
    let strings = bytes
        .iter()
        .map(|b| get_zoom_strings(b, chr_tree, coordinate))
        .collect::<Result<Vec<Vec<String>>, SearchError>>()?;
    Ok(strings.into_iter().flatten().collect())
}

fn data_to_bw_strings(
    bytes: &[Vec<u8>],
    chr_tree: &BigwigChrTree,
    coord: &Coordinate,
) -> Result<Vec<String>, SearchError> {
    let strings = bytes
        .iter()
        .map(|b| get_bw_data_strings(b, chr_tree, coord))
        .collect::<Result<Vec<Vec<String>>, SearchError>>()?;
    Ok(strings.into_iter().flatten().collect())
}

fn data_to_bb_strings(
    bytes: &[Vec<u8>],
    chr_tree: &BigwigChrTree,
    coord: &Coordinate,
) -> Result<Vec<String>, SearchError> {
    let strings = bytes
        .iter()
        .map(|b| get_bb_data_strings(b, chr_tree, coord))
        .collect::<Result<Vec<Vec<String>>, SearchError>>()?;
    Ok(strings.into_iter().flatten().collect())
}

/// Cuts each leaf's block out of `data` and decompresses it if `is_compressed`.
///
/// `data` holds the bytes for `range`, which must begin at or before every leaf.  A block
/// that runs past the end of `data` is cut short, and an empty block is returned as-is.
///
/// # Errors
///
/// Returns [`CodecError`] if a block fails to decompress.
pub fn decompress_data(
    data: &[u8],
    leaves: &[RTreeLeaf],
    range: &Range<u64>,
    is_compressed: bool,
) -> Result<Vec<Vec<u8>>, CodecError> {
    let mut decompressed_blocks: Vec<Vec<u8>> = Vec::new();

    for leaf in leaves {
        let begin = (leaf.data_offset - range.start) as usize;
        let end = std::cmp::min(begin + leaf.data_size as usize, data.len());
        let compressed = data[begin..end].to_vec();

        if is_compressed && !compressed.is_empty() {
            let decompressed_block = decompress_auto(&compressed)?;
            decompressed_blocks.push(decompressed_block);
        } else {
            decompressed_blocks.push(compressed);
        };
    }
    Ok(decompressed_blocks)
}

/// Looks up the chromosome id for `coordinate` in the file's chromosome tree.
///
/// # Errors
///
/// Returns [`SearchError::InvalidRequest`] if the chromosome is not in the file.
pub fn get_bw_chromosome_id(
    index: &BigwigIndex,
    coordinate: &Coordinate,
) -> Result<u32, SearchError> {
    match index
        .chromosome_tree
        .get_chromosome_id(coordinate.get_chromosome())
    {
        Some(id) => Ok(id),
        _ => Err(SearchError::InvalidRequest {
            reason: "Chromosome not found".to_string(),
            requested: coordinate.get_chromosome().to_string(),
        }),
    }
}

/// Searches a BigWig file for data overlapping each of [`SearchOptions::coordinates`].
///
/// The index is embedded in the file; it is taken from `options.bigwig_index` if present,
/// otherwise read from `file_path`, and is returned in the [`SearchResult`].
///
/// A zoom level is chosen per coordinate from the coordinate's length.  When one matches,
/// that coordinate's lines are zoom summaries; otherwise they are the raw data points.
/// `lines` has one entry per coordinate, in the order the coordinates were given.  The
/// entry is empty when the coordinate names a chromosome that is not in the file or has no
/// data.  The column-name header is always returned in [`SearchResult::header`].
///
/// # Errors
///
/// Returns [`SearchError::ReadError`] if the index or data cannot be read,
/// [`SearchError::CodecError`] if a block fails to decompress, and
/// [`SearchError::ParseError`] if the index or a data section is malformed.
pub async fn bigwig_search(
    store_service: &StoreService,
    options: &SearchOptions,
) -> Result<SearchResult, SearchError> {
    let index = get_bw_index(store_service, options).await?;
    let is_compressed = index.header.is_compressed();
    let (data, index_data) = fetch_data(store_service, &options.coordinates, &index).await?;
    let decompressed_data = decompress(&data, &index_data, is_compressed)?;

    let mut result = SearchResult::new();
    result.header = Some(Box::new(BigWigHeader {}));
    result.coordinates = options.coordinates.iter().map(|c| c.to_string()).collect();
    result.lines = get_lines(
        &options.coordinates,
        &index_data,
        &index.chromosome_tree,
        &decompressed_data,
    )?;
    result.bigwig_index = Some(index);

    Ok(result)
}

/// Returns `options.bigwig_index` if set, otherwise reads the index from `options.file_path`.
///
/// # Errors
///
/// Returns the error from [`BigwigIndex::new`] when the index has to be read.
pub async fn get_bw_index(
    store_service: &StoreService,
    options: &SearchOptions,
) -> Result<BigwigIndex, SearchError> {
    match &options.bigwig_index {
        Some(index) => Ok(index.clone()),
        _ => Ok(BigwigIndex::new(store_service, &options.file_path).await?),
    }
}

/// R-tree lookup results for a list of coordinates.
///
/// Every `Vec` has one entry per coordinate, in the order the coordinates were given.
pub struct BigWigIndexData {
    /// Magic number from the file header.
    pub magic: u32,
    /// Byte range spanning the coordinate's leaves; see [`get_range_from_leaves`].
    pub ranges: Vec<Range<u64>>,
    /// R-tree leaves overlapping the coordinate; empty if none or the chromosome is unknown.
    pub leaves: Vec<Vec<RTreeLeaf>>,
    /// Zoom level used for the coordinate, or `None` for full-resolution data.
    pub zoom_headers: Vec<Option<ZoomHeader>>,
    /// Path of the file the index belongs to.
    pub file_path: String,
}

/// Finds the zoom level and overlapping R-tree leaves for each coordinate.
///
/// A coordinate whose chromosome is not in the file gets no leaves and no zoom header.
///
/// # Errors
///
/// Returns [`SearchError::ReadError`] if an R-tree cannot be read and
/// [`SearchError::ParseError`] if it is malformed.
pub async fn read_index(
    store_service: &StoreService,
    coordinates: &[Coordinate],
    index: &BigwigIndex,
) -> Result<BigWigIndexData, SearchError> {
    let magic = index.header.magic;
    let mut ranges: Vec<Range<u64>> = Vec::with_capacity(coordinates.len());
    let mut leaves: Vec<Vec<RTreeLeaf>> = Vec::with_capacity(coordinates.len());
    let mut zoom_headers: Vec<Option<ZoomHeader>> = Vec::with_capacity(coordinates.len());

    for coord in coordinates {
        let zoom_header = index.get_zoom_header(coord);
        let Ok(chr_id) = get_bw_chromosome_id(index, coord) else {
            ranges.push(get_range_from_leaves(&[]));
            leaves.push(Vec::new());
            zoom_headers.push(None);
            continue;
        };
        let index_offset = get_index_begin(index, &zoom_header);
        let index_end = get_index_end(store_service, index, &zoom_header).await?;
        let r_tree =
            RTree::from_file(store_service, &index.file_path, index_offset..index_end).await?;
        let leaves_instance = r_tree.get_overlapping_leaves(chr_id, coord);
        let range = get_range_from_leaves(&leaves_instance);

        ranges.push(range);
        leaves.push(leaves_instance);
        zoom_headers.push(zoom_header);
    }
    Ok(BigWigIndexData {
        magic,
        ranges,
        leaves,
        zoom_headers,
        file_path: index.file_path.to_string(),
    })
}

/// Returns the byte range to fetch for each coordinate, `0..0` for coordinates with no leaves.
pub fn get_ranges(coordinates: &[Coordinate], index_data: &BigWigIndexData) -> Vec<Range<u64>> {
    let mut fetch_ranges: Vec<Range<u64>> = Vec::new();
    for i in 0..coordinates.len() {
        if !index_data.leaves[i].is_empty() {
            let range = index_data.ranges[i].clone();
            fetch_ranges.push(range);
        } else {
            // An empty range keeps one fetch result per coordinate, so results stay aligned with coordinates.
            fetch_ranges.push(Range { start: 0, end: 0 });
        }
    }
    fetch_ranges
}

/// Looks up each coordinate in the index and fetches its raw data bytes.
///
/// Returns one byte buffer per coordinate, aligned with the returned [`BigWigIndexData`].
/// The buffers are still compressed if the file is.
///
/// # Errors
///
/// Returns the error from [`read_index`], or [`SearchError::ReadError`] if the data
/// cannot be read.
pub async fn fetch_data(
    store_service: &StoreService,
    coordinates: &[Coordinate],
    index: &BigwigIndex,
) -> Result<(Vec<Vec<u8>>, BigWigIndexData), SearchError> {
    let index_data = read_index(store_service, coordinates, index).await?;
    let ranges = get_ranges(coordinates, &index_data);

    let data = index
        .get_data(store_service, &ranges, &index.file_path)
        .await?;

    Ok((data, index_data))
}

/// Splits each coordinate's bytes from [`fetch_data`] into its leaf blocks, decompressing
/// them if `is_compressed`.
///
/// # Errors
///
/// Returns [`SearchError::CodecError`] if a block fails to decompress.
pub fn decompress(
    data: &[Vec<u8>],
    index_data: &BigWigIndexData,
    is_compressed: bool,
) -> Result<Vec<Vec<Vec<u8>>>, SearchError> {
    let mut decompressed_data: Vec<Vec<Vec<u8>>> = Vec::new();

    for (i, data_point) in data.iter().enumerate() {
        let decompressed = decompress_data(
            data_point,
            &index_data.leaves[i],
            &index_data.ranges[i],
            is_compressed,
        )
        .map_err(|e| SearchError::CodecError {
            path: index_data.file_path.clone(),
            source: e,
        })?;
        decompressed_data.push(decompressed);
    }

    Ok(decompressed_data)
}

/// Returns `columns` joined by tabs as a single line, or nothing if `include_header` is false.
pub fn get_header_lines(columns: &[&str], include_header: bool) -> Vec<String> {
    if include_header {
        vec![
            columns
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<String>>()
                .join("\t"),
        ]
    } else {
        Vec::new()
    }
}

fn get_index_begin(index: &BigwigIndex, zoom_header: &Option<ZoomHeader>) -> u64 {
    match zoom_header {
        Some(zoom_header) => zoom_header.index_offset,
        None => index.header.full_index_offset,
    }
}

async fn get_index_end(
    store_service: &StoreService,
    index: &BigwigIndex,
    zoom_header: &Option<ZoomHeader>,
) -> Result<u64, SearchError> {
    match zoom_header {
        Some(zoom_header) => {
            index
                .get_end_for_zoom_header(store_service, zoom_header, &index.file_path)
                .await
        }
        None => {
            index
                .get_full_index_end(store_service, &index.file_path)
                .await
        }
    }
}

/// Returns the byte range spanning every leaf's data block.
///
/// For an empty slice the range is `u64::MAX..u64::MAX`.
pub fn get_range_from_leaves(leaves: &[RTreeLeaf]) -> Range<u64> {
    let begin = leaves
        .iter()
        .map(|l| l.data_offset)
        .min()
        .unwrap_or(u64::MAX);
    let end = leaves
        .iter()
        .map(|l| l.data_offset + l.data_size)
        .max()
        .unwrap_or(u64::MAX);
    begin..end
}
