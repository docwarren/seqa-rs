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

use seqa_core::api::search::search_features;
use seqa_core::api::search_options::SearchOptions;
use seqa_core::coordinate::Coordinate;
use seqa_core::stores::StoreService;

const VCF_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/mock_data/NA12878.gatk.cnv.vcf.gz"
);

const HG19_CHRX_LENGTH: u32 = 155270560;

const LONGEST_CHROMOSOME_LENGTHS: [(&str, u32); 25] = [
    ("chr1", 249250621),
    ("chr2", 243199373),
    ("chr3", 198295559),
    ("chr4", 191154276),
    ("chr5", 181538259),
    ("chr6", 171115067),
    ("chr7", 159345973),
    ("chr8", 146364022),
    ("chr9", 141213431),
    ("chr10", 135534747),
    ("chr11", 135086622),
    ("chr12", 133851895),
    ("chr13", 115169878),
    ("chr14", 107349540),
    ("chr15", 102531392),
    ("chr16", 90354753),
    ("chr17", 83257441),
    ("chr18", 80373285),
    ("chr19", 59128983),
    ("chr20", 64444167),
    ("chr21", 48129895),
    ("chr22", 51304566),
    ("chrX", 156040895),
    ("chrY", 59373566),
    ("chrM", 16571),
];

fn whole_chromosome_options(chromosome: &str) -> SearchOptions {
    let regions = vec![chromosome.to_string()];
    SearchOptions::new(VCF_PATH, &regions)
        .unwrap_or_else(|error| panic!("{chromosome} rejected: {error}"))
}

fn whole_chromosome_coordinate(chromosome: &str) -> Coordinate {
    let options = whole_chromosome_options(chromosome);
    options.coordinates[0].clone()
}

async fn search_whole_chromosome(chromosome: &str) -> Vec<String> {
    let options = whole_chromosome_options(chromosome).set_include_header(false);
    let store_service = StoreService::new();
    let mut result = search_features(&store_service, &options)
        .await
        .unwrap_or_else(|error| panic!("search for {chromosome} failed: {error}"));
    result.lines.remove(0)
}

fn record_position(record: &str) -> u32 {
    let fields: Vec<&str> = record.split('\t').collect();
    fields[1].parse().unwrap()
}

fn all_records_on_chromosome(records: &[String], chromosome: &str) -> bool {
    let prefix = format!("{chromosome}\t");
    records.iter().all(|record| record.starts_with(&prefix))
}

#[test]
fn whole_chromosome_regions_span_the_longest_length_of_every_chromosome() {
    for (chromosome, expected_end) in LONGEST_CHROMOSOME_LENGTHS {
        let coordinate = whole_chromosome_coordinate(chromosome);
        assert_eq!(coordinate.chromosome, chromosome);
        assert_eq!(coordinate.begin, 1, "begin for {chromosome}");
        assert_eq!(coordinate.end, expected_end, "end for {chromosome}");
    }
}

#[test]
fn whole_chromosome_without_prefix_uses_the_same_length() {
    let coordinate = whole_chromosome_coordinate("X");
    assert_eq!(coordinate.chromosome, "X");
    assert_eq!(coordinate.begin, 1);
    assert_eq!(coordinate.end, 156040895);
}

#[tokio::test]
async fn whole_chrx_search_returns_records_beyond_the_hg19_length() {
    let records = search_whole_chromosome("chrX").await;
    assert_eq!(records.len(), 376);
    let all_on_chrx = all_records_on_chromosome(&records, "chrX");
    assert!(all_on_chrx);
    let last_record = records.last().unwrap();
    let last_position = record_position(last_record);
    assert_eq!(last_position, 156017606);
    let records_beyond_hg19 = records
        .iter()
        .filter(|record| record_position(record) > HG19_CHRX_LENGTH)
        .count();
    assert_eq!(records_beyond_hg19, 5);
}

#[tokio::test]
async fn whole_chr1_search_returns_every_chr1_record() {
    let records = search_whole_chromosome("chr1").await;
    assert_eq!(records.len(), 695);
    let all_on_chr1 = all_records_on_chromosome(&records, "chr1");
    assert!(all_on_chr1);
    let last_record = records.last().unwrap();
    let last_position = record_position(last_record);
    assert_eq!(last_position, 248686560);
}

#[tokio::test]
async fn whole_chrm_search_on_a_file_without_chrm_returns_no_records() {
    let records = search_whole_chromosome("chrM").await;
    assert!(records.is_empty(), "{records:?}");
}
