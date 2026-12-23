//! Regenerates every raster logo file from the SVG sources in `assets/logo`.
//!
//! `cargo run --manifest-path tools/brandgen/Cargo.toml --release` from anywhere.
//! Pass `--preview <dir>` to also render the wordmarks and light mark to PNG for checking.

use resvg::{tiny_skia, usvg};
use std::error::Error;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::Arc;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const PNG_SIZES: [u32; 8] = [16, 24, 32, 48, 64, 128, 256, 512];
const ICO_SIZES: [u32; 6] = [16, 24, 32, 48, 64, 256];
/// Sizes up to this use the simplified small mark.
const SMALL_MAX: u32 = 32;

fn load(path: &Path, fonts: bool) -> Result<usvg::Tree> {
    let mut options = usvg::Options::default();
    if fonts {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        options.fontdb = Arc::new(db);
    }
    let data = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    usvg::Tree::from_data(&data, &options).map_err(|e| format!("{}: {e}", path.display()).into())
}

fn render(tree: &usvg::Tree, width: u32) -> Result<tiny_skia::Pixmap> {
    let size = tree.size();
    let scale = width as f32 / size.width();
    let height = (size.height() * scale).round() as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or("empty image size")?;
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(tree, transform, &mut pixmap.as_mut());
    Ok(pixmap)
}

fn icon_image(pixmap: &tiny_skia::Pixmap) -> ico::IconImage {
    // ICO wants straight (not premultiplied) alpha.
    let rgba = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    ico::IconImage::from_rgba_data(pixmap.width(), pixmap.height(), rgba)
}

fn main() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let logo = root.join("assets/logo");
    let full = load(&logo.join("manifold-mark.svg"), false)?;
    let small = load(&logo.join("manifold-mark-small.svg"), false)?;
    let tree_for = |n: u32| if n <= SMALL_MAX { &small } else { &full };

    for n in PNG_SIZES {
        render(tree_for(n), n)?.save_png(logo.join(format!("manifold-{n}.png")))?;
    }

    let mut icon = ico::IconDir::new(ico::ResourceType::Icon);
    for n in ICO_SIZES {
        let image = icon_image(&render(tree_for(n), n)?);
        icon.add_entry(ico::IconDirEntry::encode(&image)?);
    }
    let ico_path = logo.join("manifold.ico");
    icon.write(File::create(&ico_path)?)?;

    fs::create_dir_all(root.join("docs/assets"))?;
    fs::copy(&ico_path, root.join("docs/favicon.ico"))?;
    fs::copy(
        logo.join("manifold-256.png"),
        root.join("docs/assets/logo.png"),
    )?;

    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, dir] = args.as_slice()
        && flag == "--preview"
    {
        let dir = PathBuf::from(dir);
        fs::create_dir_all(&dir)?;
        for name in ["mark-light", "wordmark", "wordmark-light"] {
            let tree = load(&logo.join(format!("manifold-{name}.svg")), true)?;
            render(&tree, 880)?.save_png(dir.join(format!("{name}.png")))?;
        }
    }
    println!("logo rasters written to {}", logo.display());
    Ok(())
}
