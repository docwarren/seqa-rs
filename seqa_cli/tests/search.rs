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

#[test]
fn bad_coordinate_exits_with_an_error_naming_it() {
    let output = Command::new(env!("CARGO_BIN_EXE_seqa"))
        .args(["search", VCF_PATH, "chr1:abc"])
        .output()
        .expect("failed to run seqa");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("chr1:abc"), "{stderr}");
    assert!(!stderr.contains("panicked"), "{stderr}");
}
