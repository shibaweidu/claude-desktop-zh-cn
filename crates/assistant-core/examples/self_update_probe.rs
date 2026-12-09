#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let info = assistant_core::self_update::SelfUpdater::new()?
        .check()
        .await
        .map_err(anyhow::Error::msg)?;
    println!("{}", serde_json::to_string(&info)?);
    Ok(())
}
