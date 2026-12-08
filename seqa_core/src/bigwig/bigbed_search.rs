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
use crate::api::search_error::SearchError;
use crate::api::search_options::SearchOptions;
use crate::api::search_result::SearchResult;
use crate::bigwig::bigbed_data::BigbedData;
use crate::bigwig::bigbed_header::BigBedHeader;
use crate::bigwig::bigwig_search::{decompress, fetch_data, get_bw_index, get_lines};
use crate::bigwig::index::chr_tree::BigwigChrTree;
use crate::bigwig::index::r_tree::overlaps::Overlaps;
use crate::coordinate::Coordinate;
use crate::stores::StoreService;

/// Decodes every record in a decompressed BigBed data block and keeps those that overlap `coord`.
///
/// # Errors
///
/// Returns [`SearchError::ParseError`] if a record in the block is truncated.
pub fn decode_bb_data(
    bytes: &[u8],
    chr_tree: &BigwigChrTree,
    coord: &Coordinate,
) -> Result<Vec<BigbedData>, SearchError> {
    let mut data = Vec::new();
    let mut offset = 0;
    let chromosome_id = chr_tree
        .get_chromosome_id(coord.get_chromosome())
        .unwrap_or(0);

    while offset < bytes.len() {
        let bigbed_data = BigbedData::from_bytes(&bytes[offset..], chr_tree)?;
        offset += bigbed_data.size;

        if bigbed_data.overlaps(
            chromosome_id,
            chromosome_id,
            coord.get_begin(),
            coord.get_end(),
        ) {
            data.push(bigbed_data);
        }
    }

    Ok(data)
}

/// Formats each record from [`decode_bb_data`] as a tab-separated line.
///
/// # Errors
///
/// Returns the error from [`decode_bb_data`].
pub fn get_bb_data_strings(
    bytes: &[u8],
    chr_tree: &BigwigChrTree,
    coord: &Coordinate,
) -> Result<Vec<String>, SearchError> {
    Ok(decode_bb_data(bytes, chr_tree, coord)?
        .iter()
        .map(|d| format!("{}", d))
        .collect())
}

/// Searches a BigBed file for records overlapping each of [`SearchOptions::coordinates`].
///
/// BigBed files share the same index structure as BigWig files (same header, chr tree,
/// r-tree), so this works like [`crate::bigwig::bigwig_search::bigwig_search`] except
/// the data blocks hold BED records.  The index is taken from `options.bigbed_index` if
/// present and is returned in the [`SearchResult`].
///
/// `lines` has one entry per coordinate, in the order the coordinates were given.  The
/// entry is empty when the coordinate names a chromosome that is not in the file or has no
/// records.  The column-name header is always returned in [`SearchResult::header`].
///
/// # Errors
///
/// Returns [`SearchError::ReadError`] if the index or data cannot be read,
/// [`SearchError::CodecError`] if a block fails to decompress, and
/// [`SearchError::ParseError`] if the index or a record is malformed.
pub async fn bigbed_search(
    store_service: &StoreService,
    options: &SearchOptions,
) -> Result<SearchResult, SearchError> {
    let index = get_bw_index(store_service, options).await?;
    let is_compressed = index.header.is_compressed();
    let (data, index_data) = fetch_data(store_service, &options.coordinates, &index).await?;
    let decompressed_data = decompress(&data, &index_data, is_compressed)?;

    let mut result = SearchResult::new();
    result.header = Some(Box::new(BigBedHeader {}));
    result.coordinates = options.coordinates.iter().map(|c| c.to_string()).collect();
    result.lines = get_lines(
        &options.coordinates,
        &index_data,
        &index.chromosome_tree,
        &decompressed_data,
    )?;
    result.bigbed_index = Some(index.clone());
    Ok(result)
}
