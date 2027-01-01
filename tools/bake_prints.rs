use std::{fmt::Write, fs, io::Cursor, path::PathBuf};

fn encode(png_bytes: &[u8]) -> Option<([u32; 2], Vec<u8>)> {
    let mut decoder = png::Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::ALPHA | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let len = reader.output_buffer_size()?;
    i32::try_from(len).ok()?;
    let mut pixels = vec![0; len];
    let info = reader.next_frame(&mut pixels).ok()?;
    if info.color_type != png::ColorType::Rgba || info.buffer_size() != len {
        return None;
    }
    // A standard raw LZ4 block. Dimensions come from the source PNG.
    let block = lz4::block::compress(&pixels, None, false).ok()?;
    (block.len() < len / 4).then_some(([info.width, info.height], block))
}

pub fn bake() {
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let mut source = String::from("fn restore_print(png: &[u8]) -> Option<Picture> {\n");
    for (name, symbol) in [
        ("miku-plush", "MODEL"),
        ("santa", "SANTA"),
        ("sheep", "SHEEP"),
    ] {
        let path = format!("assets/models/{name}.glb");
        println!("cargo:rerun-if-changed={path}");
        let bytes = fs::read(&path).unwrap();
        let model = gltf::Gltf::from_slice(&bytes).unwrap();
        let Some(bin) = model.blob.as_deref().filter(|b| bytes.ends_with(b)) else {
            continue;
        };
        let start = bytes.len() - bin.len();
        for image in model.images() {
            let gltf::image::Source::View {
                view,
                mime_type: "image/png",
            } = image.source()
            else {
                continue;
            };
            let lo = start + view.offset();
            let hi = lo + view.length();
            let Some(([width, height], block)) = bytes.get(lo..hi).and_then(encode) else {
                continue;
            };
            let file = format!("{name}-{}.lz4block", image.index());
            fs::write(out.join(&file), block).unwrap();
            writeln!(source,r#"if {symbol}.get({lo}..{hi}) == Some(png) {{
                return expand_print([{width}, {height}], include_bytes!(concat!(env!("OUT_DIR"), "/{file}")));
            }}"#).unwrap();
        }
    }
    source.push_str("None}\n");
    fs::write(out.join("packed.rs"), source).unwrap();
}
