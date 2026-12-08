use seqa_core::coordinate::Coordinate;
use seqa_core::models::coordinate_system::CoordinateSystem;
use seqa_core::stores::StoreService;
use seqa_draw::genes;

#[tokio::main]
pub async fn main() {
    let file = "file:///home/drew/.local/share/com.drew.seqa-tauri/resources/hg38-mane-bb/mane.bb";
    let service = StoreService::new();
    let coordinates = vec!(Coordinate {
        chromosome: "chr2".to_string(),
        begin: 1,
        end: 230000000,
        system: CoordinateSystem::OneBasedClosed,
    });
    let result = genes::search(&service, file, &coordinates).await;
    if let Err(err) = result {
        eprintln!("{:?}", err);
    }
}
