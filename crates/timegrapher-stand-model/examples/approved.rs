//! Prints what `APPROVED.toml`'s `[sources]` and `[golden]` sections must
//! hold for the crate as it is: run it after a model change the owner has
//! signed off, and paste the output over those two sections.
//!
//! `cargo run --release -p timegrapher-stand-model --example approved`

fn main() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    println!("[sources]");
    println!(
        "libm = \"{}\"",
        timegrapher_stand_model::approved::libm_pin(dir)
    );
    println!(
        "sha256 = \"{}\"",
        timegrapher_stand_model::approved::sources_hash(dir)
    );
    println!();
    println!("[golden]");
    let n = timegrapher_stand_model::picture_states().len();
    let hash = |i| timegrapher_stand_model::golden::hash(i).unwrap_or_else(|| "NaN".into());
    println!("sweep = \"{}\"", hash(0));
    let list = |from: usize| {
        (from..from + n)
            .map(|i| format!("    \"{}\",", hash(i)))
            .collect::<Vec<_>>()
            .join("\n")
    };
    println!("behind = [\n{}\n]", list(1));
    println!("front = [\n{}\n]", list(1 + n));
}
