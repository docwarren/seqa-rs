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

use std::process::Command;

const VCF_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../seqa_core/mock_data/NA12878.gatk.cnv.vcf.gz"
);

fn search_vcf(region: &str) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_seqa"))
        .args(["search", VCF_PATH, region])
        .output()
        .expect("failed to run seqa");
    assert!(
        output.status.success(),
        "seqa search {region} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("seqa printed invalid UTF-8")
}

#[test]
fn whole_chrx_search_prints_records_beyond_the_hg19_length() {
    let stdout = search_vcf("chrX");
    let records: Vec<&str> = stdout.lines().collect();
    assert_eq!(records.len(), 376);
    let all_on_chrx = records.iter().all(|record| record.starts_with("chrX\t"));
    assert!(all_on_chrx);
    let last_record = records.last().unwrap();
    assert!(
        last_record.starts_with("chrX\t156017606\t"),
        "{last_record}"
    );
}
