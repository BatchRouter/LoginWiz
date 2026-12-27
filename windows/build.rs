//! Turns the icon into plain pixels, so that nothing has to read a picture
//! file inside the sign-in screen of Windows.
use std::{env, fs, path::Path};

const SIDE: u32 = 128;
const EDGE: u32 = 12;
/// The dark of the Wiz apps.
const GROUND: [u8; 4] = [0x11, 0x18, 0x21, 0xff];

fn main() {
    let icon = "../assets/loginwiz.png";
    println!("cargo::rerun-if-changed={icon}");
    let icon = image::open(icon).unwrap().to_rgba8();
    let icon = image::imageops::thumbnail(&icon, SIDE - 2 * EDGE, SIDE - 2 * EDGE);
    // Windows shows what should be clear as black, so there is a ground.
    let mut picture = image::RgbaImage::from_pixel(SIDE, SIDE, image::Rgba(GROUND));
    image::imageops::overlay(&mut picture, &icon, EDGE.into(), EDGE.into());
    // In the order that Windows wants.
    let pixels: Vec<u8> = picture
        .pixels()
        .flat_map(|pixel| {
            let [red, green, blue, alpha] = pixel.0;
            [blue, green, red, alpha]
        })
        .collect();
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("icon"),
        pixels,
    )
    .unwrap();
}
