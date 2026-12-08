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

#[derive(Debug, Default)]
pub struct ZoomData {
    pub chrom_id: u32,
    pub chrom_name: String,
    pub chrom_start: u32,
    pub chrom_end: u32,
    pub valid_count: u32,
    pub min: f32,
    pub max: f32,
    pub sum: f32,
    pub sum_squares: f32,
}

impl ZoomData {
    pub const SIZE: usize = 32; // Size in bytes of a ZoomData record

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
    fn overlaps(&self, chrom_id1: u32, chrom_id2: u32, start: u32, end: u32) -> bool {
        ((chrom_id2 > self.chrom_id) || (chrom_id2 == self.chrom_id && end >= self.chrom_start))
            && ((chrom_id1 < self.chrom_id)
                || (chrom_id1 == self.chrom_id && start <= self.chrom_end))
    }
}
