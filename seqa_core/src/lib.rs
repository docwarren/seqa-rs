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

//! # seqa_core
//!
//! Core library for querying genomic files across cloud and local storage backends.
//!
//! Seqa supports BAM, VCF, GFF, GTF, BED, BedGraph, BigWig, BigBed, and FASTA formats,
//! with automatic index resolution and cloud-agnostic file access via [`object_store`].
//!
//! ## Quick start
//!
//! ```rust,no_run
//! use seqa_core::api::search_options::SearchOptions;
//! use seqa_core::stores::StoreService;
//! use seqa_core::api::search::search_features;
//!
//! #[tokio::main]
//! async fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     // One or more regions; results come back in the order the regions are given.
//!     let opts = SearchOptions::new(
//!         "s3://my-bucket/sample.bam",
//!         &vec!["chr1:100000-200000".to_string(), "chr2:5000-6000".to_string()],
//!     )?;
//!
//!     let store_service = StoreService::new();
//!     let result = search_features(&store_service, &opts).await?;
//!     for coordinate_lines in &result.lines {
//!         for line in coordinate_lines {
//!             println!("{}", line);
//!         }
//!     }
//!     Ok(())
//! }
//! ```
//!
//! ## Coordinate system
//!
//! Query strings passed to [`api::search_options::SearchOptions::new`] are **1-based closed**,
//! e.g. `chr1:1-10` is the first ten bases. Every [`coordinate::Coordinate`] carries its
//! [`models::coordinate_system::CoordinateSystem`] and is converted to **0-based half-open**
//! before comparing, so coordinates from different systems can be compared directly:
//! ```rust
//! use seqa_core::coordinate::Coordinate;
//! use seqa_core::models::coordinate_system::CoordinateSystem;
//!
//! let coord1 = Coordinate::new("chr1:1-10", CoordinateSystem::OneBasedClosed).unwrap();
//! let coord2 = Coordinate::new("1:10-100", CoordinateSystem::ZeroBasedHalfOpen).unwrap();
//! assert!(!coord1.overlaps(&coord2))
//! ```
//!
//! ## Storage backends
//!
//! [`stores::StoreService`] picks the backend from the URL scheme and builds each client
//! the first time it is used, then reuses it for the same bucket or host:
//! - `s3://` — AWS S3 (credentials from `AWS_*` environment variables)
//! - `az://` — Azure Blob Storage (credentials from `AZURE_*` environment variables)
//! - `gs://` — Google Cloud Storage (credentials from `GOOGLE_*` environment variables)
//! - `file://` or a local path (`/`, `./`, `../`) — local filesystem
//! - `http(s)://` — HTTP/HTTPS
//!
//! ## Decoded BigWig and BigBed records
//!
//! [`bigwig`] is public so callers can get typed records instead of text lines:
//! [`bigwig::bigwig_search::fetch_data`] and [`bigwig::bigwig_search::decompress`] return
//! the data blocks for each coordinate, and [`bigwig::bigwig_search::decode_bw_data`],
//! [`bigwig::bigbed_search::decode_bb_data`] and [`bigwig::index::util::decode_zoom_bytes`]
//! turn a block into [`bigwig::bigwig_data::DataPoint`]s, [`bigwig::bigbed_data::BigbedData`]
//! or [`bigwig::zoom_data::ZoomData`].
//!
//! ## Reference data
//!
//! [`reference_data`] provides gene coordinates (RefSeq and GENCODE) and cytobands for hg19
//! and hg38. The data is bundled into the binary as CSV, so it needs no files or database at
//! runtime, and it is always available (there is no feature flag).

pub mod api;
pub(crate) mod bam;
pub mod bigwig;
pub(crate) mod byte_util;
pub(crate) mod codecs;
pub mod coordinate;
pub(crate) mod fasta;
pub(crate) mod genome;
pub mod indexes;
pub mod models;
pub mod reference_data;
pub mod stores;
pub(crate) mod tabix;
pub(crate) mod traits;
pub mod utils;

// Index and header types returned in `SearchResult` and accepted by `SearchOptions`, so
// callers can cache them between searches.
pub use bam::bai::BaiIndex;
pub use bam::bam_header::header::BamHeader;
pub use bigwig::index::bigwig_index::BigwigIndex;
pub use fasta::fai::FaiIndex;
pub use tabix::tabix_header::TabixHeader;
pub use tabix::tabix_index::TabixIndex;

pub use codecs::codec_error::CodecError;
pub use traits::to_lines::ToLines;
