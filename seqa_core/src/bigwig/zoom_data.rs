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
use crate::bigwig::index::r_tree::overlaps::Overlaps;
use crate::byte_util::{read_f32, read_u32};
use crate::{api::search_error::SearchError, bigwig::index::chr_tree::BigwigChrTree};
use std::fmt::{Display, Formatter};

/// One zoom-level summary record, covering an interval at reduced resolution.
#[derive(Debug, Default)]
pub struct ZoomData {
    /// Chromosome id from the file's chromosome tree.
    pub chrom_id: u32,
    /// Chromosome name for `chrom_id`.
    pub chrom_name: String,
    /// 0-based begin of the summarised interval.
    pub chrom_start: u32,
    /// 0-based exclusive end of the summarised interval.
    pub chrom_end: u32,
    /// Number of bases in the interval that have data.
    pub valid_count: u32,
    /// Smallest value in the interval.
    pub min: f32,
    /// Largest value in the interval.
    pub max: f32,
    /// Sum of values over the valid bases.
    pub sum: f32,
    /// Sum of squared values over the valid bases.
    pub sum_squares: f32,
}

impl ZoomData {
    /// Byte size of one zoom record.
    pub const SIZE: usize = 32;

    /// Decodes the zoom record at the start of `bytes`.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError::ParseError`] if `bytes` is shorter than [`ZoomData::SIZE`] or the
    /// chromosome id is not in `chr_tree`.
    pub fn from_bytes(bytes: &[u8], chr_tree: &BigwigChrTree) -> Result<Self, SearchError> {
        if bytes.len() < 32 {
            return Err(SearchError::ParseError(ParsingError::InsufficientBytes));
        }

        let mut i = 0;

        let chrom_id = read_u32(bytes, i)?;
        i += 4;
        let chrom_start = read_u32(bytes, i)?;
        i += 4;
        let chrom_end = read_u32(bytes, i)?;
        i += 4;
        let valid_count = read_u32(bytes, i)?;
        i += 4;
        let min = read_f32(bytes, i)?;
        i += 4;
        let max = read_f32(bytes, i)?;
        i += 4;
        let sum = read_f32(bytes, i)?;
        i += 4;
        let sum_squares = read_f32(bytes, i)?;

        let chrom_name = chr_tree
            .get_chromosome_name(chrom_id)
            .ok_or(SearchError::ParseError(ParsingError::FormatError(
                "chromosome not found".to_string(),
            )))?;

        Ok(ZoomData {
            chrom_id,
            chrom_name,
            chrom_start,
            chrom_end,
            valid_count,
            min,
            max,
            sum,
            sum_squares,
        })
    }
}

impl Display for ZoomData {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.chrom_name,
            self.chrom_start,
            self.chrom_end,
            self.valid_count,
            self.min,
            self.max,
            self.sum,
            self.sum_squares
        )
    }
}

impl Overlaps for ZoomData {
    fn overlaps(&self, chrom_id1: u32, chrom_id2: u32, begin: u32, end: u32) -> bool {
        ((chrom_id2 > self.chrom_id) || (chrom_id2 == self.chrom_id && end >= self.chrom_start))
            && ((chrom_id1 < self.chrom_id)
                || (chrom_id1 == self.chrom_id && begin <= self.chrom_end))
    }
}
