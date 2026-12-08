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
use crate::byte_util::{read_u16, read_u32, read_u64};
use serde::{Deserialize, Serialize};

/// The 64-byte header at the start of a BigWig or BigBed file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BigwigHeader {
    pub magic: u32,
    pub version: u16,
    pub zoom_levels: u16,
    pub chromosome_tree_offset: u64,
    pub full_data_offset: u64,
    pub full_index_offset: u64,
    pub field_count: u16,
    pub defined_field_count: u16,
    pub auto_sql_offset: u64,
    pub total_summary_offset: u64,
    pub uncompress_buf_size: u32,
    pub reserved: u64,
}

impl Default for BigwigHeader {
    fn default() -> Self {
        Self::new()
    }
}

impl BigwigHeader {
    /// Returns a header with every field zeroed.
    pub fn new() -> Self {
        BigwigHeader {
            magic: 0,
            version: 0,
            zoom_levels: 0,
            chromosome_tree_offset: 0,
            full_data_offset: 0,
            full_index_offset: 0,
            field_count: 0,
            defined_field_count: 0,
            auto_sql_offset: 0,
            total_summary_offset: 0,
            uncompress_buf_size: 0,
            reserved: 0,
        }
    }

    /// Parses the header from the first 64 bytes of `bytes`.
    ///
    /// # Errors
    ///
    /// Returns [`ParsingError::InsufficientBytes`] if `bytes` is shorter than 64 bytes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ParsingError> {
        if bytes.len() < 64 {
            return Err(ParsingError::InsufficientBytes);
        }

        let magic = read_u32(bytes, 0)?;
        let version = read_u16(bytes, 4)?;
        let zoom_levels = read_u16(bytes, 6)?;
        let chromosome_tree_offset = read_u64(bytes, 8)?;
        let full_data_offset = read_u64(bytes, 16)?;
        let full_index_offset = read_u64(bytes, 24)?;
        let field_count = read_u16(bytes, 32)?;
        let defined_field_count = read_u16(bytes, 34)?;
        let auto_sql_offset = read_u64(bytes, 36)?;
        let total_summary_offset = read_u64(bytes, 44)?;
        let uncompress_buf_size = read_u32(bytes, 52)?;
        let reserved = read_u64(bytes, 56)?;

        // Note: reserved field may be non-zero in some BigBed files
        // The spec says it should be 0, but we don't enforce this

        Ok(BigwigHeader {
            magic,
            version,
            zoom_levels,
            chromosome_tree_offset,
            full_data_offset,
            full_index_offset,
            field_count,
            defined_field_count,
            auto_sql_offset,
            total_summary_offset,
            uncompress_buf_size,
            reserved,
        })
    }

    /// Returns true if data blocks are compressed, which the format signals with a non-zero buffer size.
    pub fn is_compressed(&self) -> bool {
        self.uncompress_buf_size != 0
    }
}
