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
use crate::byte_util::{read_f32, read_u16, read_u32};
use crate::{api::search_error::SearchError, bigwig::index::chr_tree::BigwigChrTree};
use std::fmt::{Display, Formatter};

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct BigwigData {
    pub chromosome_id: u32,
    pub begin: u32,
    pub end: u32,
    pub step: u32,
    pub span: u32,
    pub type_code: u8,
    pub reserved: u8,
    pub item_count: u16,
    pub data: Vec<DataPoint>,
    pub size: usize,
}

#[derive(Debug, Clone)]
pub struct DataPoint {
    pub chr_id: u32,
    pub chr_name: String,
    pub begin: u32,
    pub end: u32,
    pub value: f32,
}

fn read_type_1_data(bytes: &[u8], chr_id: u32) -> Result<(DataPoint, usize), SearchError> {
    let mut i = 0;
    let begin = read_u32(bytes, i)?;
    i += 4;
    let end = read_u32(bytes, i)?;
    i += 4;
    let value = read_f32(bytes, i)?;
    Ok((
        DataPoint {
            chr_id,
            chr_name: String::new(),
            begin,
            end,
            value,
        },
        12,
    ))
}

fn read_type_2_data(
    bytes: &[u8],
    chr_id: u32,
    span: u32,
) -> Result<(DataPoint, usize), SearchError> {
    let mut i = 0;
    let begin = read_u32(bytes, i)?;
    i += 4;
    let end = begin + span;
    let value = read_f32(bytes, i)?;

    Ok((
        DataPoint {
            chr_id,
            chr_name: String::new(),
            begin,
            end,
            value,
        },
        8,
    ))
}

fn read_type_3_data(
    bytes: &[u8],
    chr_id: u32,
    begin: u32,
    span: u32,
) -> Result<(DataPoint, usize), SearchError> {
    let end = begin + span;
    let value = read_f32(bytes, 0)?;
    Ok((
        DataPoint {
            chr_id,
            chr_name: String::new(),
            begin,
            end,
            value,
        },
        4,
    ))
}

impl BigwigData {
    pub const SIZE: usize = 24; // Size of the BigwigData without its datapoints.

    pub const COLUMNS: [&str; 8] = [
        "# chromosome",
        "begin",
        "end",
        "valid_count/value",
        "min?",
        "max?",
        "sum?",
        "sum_squares?",
    ];

    pub fn from_bytes(bytes: &[u8], chr_tree: &BigwigChrTree) -> Result<Self, SearchError> {
        if bytes.len() < BigwigData::SIZE {
            return Err(SearchError::ParseError(ParsingError::InsufficientBytes));
        }
        let mut i = 0;
        let chromosome_id = read_u32(bytes, i)?;
        i += 4;
        let name = chr_tree
            .get_chromosome_name(chromosome_id)
            .ok_or(SearchError::ParseError(ParsingError::FormatError(
                "unknown chromosome".to_string(),
            )))?;
        let begin = read_u32(bytes, i)?;
        i += 4;
        let end = read_u32(bytes, i)?;
        i += 4;
        let step = read_u32(bytes, i)?;
        i += 4;
        let span = read_u32(bytes, i)?;
        i += 4;

        let type_code = bytes[i];
        i += 1;
        let reserved = bytes[i];
        i += 1;

        let item_count = read_u16(bytes, i)?;

        let mut offset = BigwigData::SIZE; // Start after the header
        let mut data = Vec::new();

        for i in 0..item_count as u32 {
            let (mut data_point, bytes_read) = if type_code == 1 {
                read_type_1_data(&bytes[offset..], chromosome_id)?
            } else if type_code == 2 {
                read_type_2_data(&bytes[offset..], chromosome_id, span)?
            } else {
                let point_begin = begin + (i * step);
                read_type_3_data(&bytes[offset..], chromosome_id, point_begin, span)?
            };
            offset += bytes_read;
            data_point.chr_name = name.clone();

            data.push(data_point);
        }

        Ok(BigwigData {
            chromosome_id,
            begin,
            end,
            step,
            span,
            type_code,
            reserved,
            item_count,
            data,
            size: offset,
        })
    }
}

impl Display for BigwigData {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let mut output = String::new();
        for data_point in &self.data {
            output.push_str(&data_point.to_string());
        }
        write!(f, "{}", output)
    }
}

impl DataPoint {}

impl Display for DataPoint {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}\t{}\t{}\t{}",
            self.chr_name, self.begin, self.end, self.value
        )
    }
}

impl Overlaps for DataPoint {
    fn overlaps(&self, chrom_id1: u32, chrom_id2: u32, start: u32, end: u32) -> bool {
        ((chrom_id2 > self.chr_id) || (chrom_id2 == self.chr_id && end >= self.begin))
            && ((chrom_id1 < self.chr_id) || (chrom_id1 == self.chr_id && start <= self.end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::approx_constant)]
    fn test_read_type_2_data() {
        let begin: u32 = 5000;
        let value: f32 = 3.14;
        let span: u32 = 100;

        let mut bytes = Vec::new();
        bytes.extend_from_slice(&begin.to_le_bytes());
        bytes.extend_from_slice(&value.to_le_bytes());

        let (dp, bytes_read) = read_type_2_data(&bytes, 1, span).unwrap();
        assert_eq!(bytes_read, 8);
        assert_eq!(dp.chr_id, 1);
        assert_eq!(dp.begin, 5000);
        assert_eq!(dp.end, 5100);
        assert_eq!(dp.value, 3.14);
    }

    #[test]
    #[allow(clippy::approx_constant)]
    fn test_read_type_3_data() {
        let value: f32 = 2.718;
        let bytes = value.to_le_bytes();

        let (dp, bytes_read) = read_type_3_data(&bytes, 2, 8000, 50).unwrap();
        assert_eq!(bytes_read, 4);
        assert_eq!(dp.chr_id, 2);
        assert_eq!(dp.begin, 8000);
        assert_eq!(dp.end, 8050);
        assert_eq!(dp.value, 2.718);
    }

    fn chr_tree_with_chromosome(chromosome_id: u32, name: &str) -> BigwigChrTree {
        let mut chr_tree = BigwigChrTree::new();
        chr_tree.name_map.insert(chromosome_id, name.to_string());
        chr_tree.key_map.insert(name.to_string(), chromosome_id);
        chr_tree
    }

    #[test]
    fn from_bytes_parses_fixed_step_section_with_one_item() {
        let chromosome_id: u32 = 0;
        let begin: u32 = 1000;
        let end: u32 = 1010;
        let step: u32 = 10;
        let span: u32 = 10;
        let type_code: u8 = 3;
        let reserved: u8 = 0;
        let item_count: u16 = 1;
        let value: f32 = 1.5;

        let mut bytes = Vec::new();
        bytes.extend_from_slice(&chromosome_id.to_le_bytes());
        bytes.extend_from_slice(&begin.to_le_bytes());
        bytes.extend_from_slice(&end.to_le_bytes());
        bytes.extend_from_slice(&step.to_le_bytes());
        bytes.extend_from_slice(&span.to_le_bytes());
        bytes.push(type_code);
        bytes.push(reserved);
        bytes.extend_from_slice(&item_count.to_le_bytes());
        bytes.extend_from_slice(&value.to_le_bytes());
        assert_eq!(bytes.len(), 28);

        let chr_tree = chr_tree_with_chromosome(chromosome_id, "chr1");
        let bigwig_data = BigwigData::from_bytes(&bytes, &chr_tree).unwrap();

        assert_eq!(bigwig_data.size, 28);
        assert_eq!(bigwig_data.item_count, 1);
        assert_eq!(bigwig_data.data.len(), 1);
        assert_eq!(bigwig_data.data[0].chr_name, "chr1");
        assert_eq!(bigwig_data.data[0].begin, 1000);
        assert_eq!(bigwig_data.data[0].end, 1010);
        assert_eq!(bigwig_data.data[0].value, 1.5);
    }
}
