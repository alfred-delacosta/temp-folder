#[tokio::main]
async fn main() {
    if let Err(err) = temp_folder::run().await {
        eprintln!("{err}");
        std::process::exit(1);
    }
}
