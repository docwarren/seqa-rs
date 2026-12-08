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
use crate::bigwig::index::r_tree::overlaps::Overlaps;
use crate::{bigwig::index::chr_tree::BigwigChrTree, byte_util::read_u32};
use std::fmt::{Display, Formatter};

/// One BED record decoded from a BigBed data block.
///
/// On disk a record is: chromId (4), chromStart (4), chromEnd (4), rest (zero-terminated string).
#[derive(Debug, Clone, Default)]
pub struct BigbedData {
    /// Chromosome id from the file's chromosome tree.
    pub chrom_id: u32,
    /// Chromosome name for `chrom_id`, or `chr<id>` if the tree does not contain it.
    pub chrom_name: String,
    /// 0-based begin of the feature.
    pub chrom_start: u32,
    /// 0-based exclusive end of the feature.
    pub chrom_end: u32,
    /// Raw bytes of the tab-separated fields past the first three, without the terminator.
    pub rest: Vec<u8>,
    /// Bytes this record occupies in the block, including the zero terminator.
    pub size: usize,
}

impl BigbedData {
    /// Byte size of the fixed chromId, chromStart and chromEnd fields.
    pub const HEADER_SIZE: usize = 12;

    /// Column names for the first three fields of a formatted record.
    pub const COLUMNS: [&str; 3] = ["# chromosome", "begin", "end"];

    /// Decodes the BigBed record at the start of `bytes`.
    ///
    /// `bytes` may run on past the record; [`BigbedData::size`] says where the next one begins.
    /// An id missing from `chr_tree` is named `chr<id>` rather than rejected.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError::ParseError`] if `bytes` is shorter than [`BigbedData::HEADER_SIZE`].
    pub fn from_bytes(bytes: &[u8], chr_tree: &BigwigChrTree) -> Result<Self, SearchError> {
        if bytes.len() < Self::HEADER_SIZE {
            return Err(SearchError::ParseError(ParsingError::InsufficientBytes));
        }
        let mut i: usize = 0;
        let chrom_id = read_u32(bytes, i)?;
        i += 4;
        let chrom_start = read_u32(bytes, i)?;
        i += 4;
        let chrom_end = read_u32(bytes, i)?;

        let rest_bytes = &bytes[Self::HEADER_SIZE..];
        let null_pos = rest_bytes
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(rest_bytes.len());

        let rest = rest_bytes[..null_pos].to_vec();

        let size = if null_pos == rest_bytes.len() {
            Self::HEADER_SIZE + rest_bytes.len()
        } else {
            Self::HEADER_SIZE + null_pos + 1
        };

        let chrom_name = chr_tree
            .get_chromosome_name(chrom_id)
            .unwrap_or_else(|| format!("chr{}", chrom_id));

        Ok(BigbedData {
            chrom_id,
            chrom_name,
            chrom_start,
            chrom_end,
            rest,
            size,
        })
    }
}

impl Display for BigbedData {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        if self.rest.is_empty() {
            write!(
                f,
                "{}\t{}\t{}",
                self.chrom_name, self.chrom_start, self.chrom_end
            )
        } else {
            let rest = String::from_utf8_lossy(&self.rest).to_string();
            write!(
                f,
                "{}\t{}\t{}\t{}",
                self.chrom_name, self.chrom_start, self.chrom_end, rest
            )
        }
    }
}

impl Overlaps for BigbedData {
    fn overlaps(&self, chrom_id1: u32, chrom_id2: u32, begin: u32, end: u32) -> bool {
        ((chrom_id2 > self.chrom_id) || (chrom_id2 == self.chrom_id && end > self.chrom_start))
            && ((chrom_id1 < self.chrom_id)
                || (chrom_id1 == self.chrom_id && begin < self.chrom_end))
    }
}
