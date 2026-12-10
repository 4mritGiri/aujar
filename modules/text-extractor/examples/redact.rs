//! Try Auto-Redact on a picture: `cargo run -p aujar-text-extractor --example redact -- in.png out.png`.

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let (Some(input), Some(output)) = (args.next(), args.next()) else {
        anyhow::bail!("usage: redact <input image> <output image>");
    };
    let picture = image::open(&input)?.to_rgba8();
    let (covered, count) = aujar_text_extractor::redact_image(
        &picture,
        &[],
        aujar_text_extractor::Engine::Auto,
        aujar_text_extractor::redact::CoverStyle::Solid,
    )?;

    covered.save(&output)?;
    println!("covered {count} area(s) -> {output}");

    Ok(())
}
