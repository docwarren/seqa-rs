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

use std::sync::OnceLock;

use crate::reference_data::parse_position;

const HG19_CONTIGS: &str = include_str!("../data/hg19.contigs.txt");
const HG38_CONTIGS: &str = include_str!("../data/hg38.contigs.txt");

const CHROMOSOME_COUNT: usize = 25;

static LONGEST_POSSIBLE_GENOME: OnceLock<[u32; CHROMOSOME_COUNT]> = OnceLock::new();

/// Converts a chromosome name to its 0-based index.
///
/// Both `"chr"` prefixed (e.g. `"chr1"`, `"chrX"`) and bare numeric/letter names
/// (e.g. `"1"`, `"X"`, `"M"`) are accepted.  Returns `None` for unrecognised names.
pub fn chr_index(chr: &str) -> Option<usize> {
    match chr {
        "chr1" => Some(0),
        "chr2" => Some(1),
        "chr3" => Some(2),
        "chr4" => Some(3),
        "chr5" => Some(4),
        "chr6" => Some(5),
        "chr7" => Some(6),
        "chr8" => Some(7),
        "chr9" => Some(8),
        "chr10" => Some(9),
        "chr11" => Some(10),
        "chr12" => Some(11),
        "chr13" => Some(12),
        "chr14" => Some(13),
        "chr15" => Some(14),
        "chr16" => Some(15),
        "chr17" => Some(16),
        "chr18" => Some(17),
        "chr19" => Some(18),
        "chr20" => Some(19),
        "chr21" => Some(20),
        "chr22" => Some(21),
        "chrX" => Some(22),
        "chrY" => Some(23),
        "chrM" => Some(24),
        "1" => Some(0),
        "2" => Some(1),
        "3" => Some(2),
        "4" => Some(3),
        "5" => Some(4),
        "6" => Some(5),
        "7" => Some(6),
        "8" => Some(7),
        "9" => Some(8),
        "10" => Some(9),
        "11" => Some(10),
        "12" => Some(11),
        "13" => Some(12),
        "14" => Some(13),
        "15" => Some(14),
        "16" => Some(15),
        "17" => Some(16),
        "18" => Some(17),
        "19" => Some(18),
        "20" => Some(19),
        "21" => Some(20),
        "22" => Some(21),
        "X" => Some(22),
        "Y" => Some(23),
        "M" => Some(24),
        "MT" => Some(24),
        "chrMT" => Some(24),
        _ => None,
    }
}

/// Returns the candidate names to try when looking up a contig in a file's
/// index/header.  The user's supplied name is tried first, followed by its
/// `chr`-prefix-flipped form, plus `M`/`MT` aliases for mitochondrial.
///
/// Examples: `"chr1"` → `["chr1", "1"]`; `"1"` → `["1", "chr1"]`;
/// `"chrM"` → `["chrM", "M", "MT", "chrMT"]`; `"MT"` → `["MT", "chrMT", "M", "chrM"]`.
pub fn chromosome_aliases(name: &str) -> Vec<String> {
    let stripped = name.strip_prefix("chr").unwrap_or(name);
    let mut out = Vec::with_capacity(4);
    out.push(name.to_string());
    if name == stripped {
        out.push(format!("chr{}", stripped));
    } else {
        out.push(stripped.to_string());
    }
    match stripped {
        "M" => {
            out.push("MT".to_string());
            out.push("chrMT".to_string());
        }
        "MT" => {
            out.push("M".to_string());
            out.push("chrM".to_string());
        }
        _ => {}
    }
    out
}

/// Returns an array of the maximum chromosome length for each index position across
/// the bundled hg19 and hg38 reference builds.
///
/// Used as a conservative upper bound when no specific genome build is given.
///
/// # Panics
///
/// Panics on first call if a bundled contig file does not hold exactly 25 positive lengths.
pub fn get_longest_possible_genome() -> [u32; CHROMOSOME_COUNT] {
    *LONGEST_POSSIBLE_GENOME.get_or_init(compute_longest_possible_genome)
}

fn compute_longest_possible_genome() -> [u32; CHROMOSOME_COUNT] {
    let hg19 = parse_contigs("hg19.contigs.txt", HG19_CONTIGS);
    let hg38 = parse_contigs("hg38.contigs.txt", HG38_CONTIGS);
    let mut longest = hg19;
    for (longest_length, hg38_length) in longest.iter_mut().zip(hg38) {
        *longest_length = (*longest_length).max(hg38_length);
    }
    longest
}

/// Parses one chromosome length per line in `chr_index` order, panicking on malformed data.
fn parse_contigs(file_name: &str, contents: &str) -> [u32; CHROMOSOME_COUNT] {
    let lengths: Vec<u32> = contents
        .lines()
        .enumerate()
        .map(|(index, line)| parse_contig_length(file_name, index, line))
        .collect();
    if lengths.len() != CHROMOSOME_COUNT {
        panic!(
            "{file_name}: expected {CHROMOSOME_COUNT} lines, found {}",
            lengths.len()
        );
    }
    let mut chromosome_lengths = [0; CHROMOSOME_COUNT];
    chromosome_lengths.copy_from_slice(&lengths);
    chromosome_lengths
}

fn parse_contig_length(file_name: &str, index: usize, line: &str) -> u32 {
    let length = parse_position(file_name, index, line);
    if length == 0 {
        panic!("{file_name} line {}: length must be positive", index + 1);
    }
    length
}

#[test]
fn test_chr_index() {
    assert_eq!(chr_index("chr1"), Some(0));
    assert_eq!(chr_index("chrX"), Some(22));
    assert_eq!(chr_index("chrM"), Some(24));
    assert_eq!(chr_index("1"), Some(0));
    assert_eq!(chr_index("X"), Some(22));
    assert_eq!(chr_index("M"), Some(24));
    assert_eq!(chr_index("chr23"), None);
    assert_eq!(chr_index("chr_unknown"), None);
}

#[test]
fn test_get_longest_possible_genome() {
    let longest = get_longest_possible_genome();
    assert_eq!(longest[0], 249250621); // chr1
    assert_eq!(longest[22], 156040895); // chrX
    assert_eq!(longest[24], 16571); // chrM
    assert_eq!(longest.len(), 25);
}

#[test]
fn test_chromosome_aliases() {
    assert_eq!(chromosome_aliases("chr1"), vec!["chr1", "1"]);
    assert_eq!(chromosome_aliases("1"), vec!["1", "chr1"]);
    assert_eq!(chromosome_aliases("chrX"), vec!["chrX", "X"]);
    assert_eq!(chromosome_aliases("X"), vec!["X", "chrX"]);
    assert_eq!(chromosome_aliases("chrM"), vec!["chrM", "M", "MT", "chrMT"]);
    assert_eq!(chromosome_aliases("M"), vec!["M", "chrM", "MT", "chrMT"]);
    assert_eq!(chromosome_aliases("MT"), vec!["MT", "chrMT", "M", "chrM"]);
    assert_eq!(
        chromosome_aliases("chrMT"),
        vec!["chrMT", "MT", "M", "chrM"]
    );
}

#[test]
#[should_panic(expected = "test.contigs.txt: expected 25 lines, found 24")]
fn test_parse_contigs_panics_on_missing_line() {
    let contents = "1000\n".repeat(24);
    parse_contigs("test.contigs.txt", &contents);
}

#[test]
#[should_panic(expected = "test.contigs.txt line 3: length must be positive")]
fn test_parse_contigs_panics_on_zero_length() {
    let contents = "1000\n1000\n0\n";
    parse_contigs("test.contigs.txt", contents);
}
