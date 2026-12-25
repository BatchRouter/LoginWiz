//! Turns the icon into plain pixels, so that nothing has to read a picture
//! file inside the sign-in screen of Windows.
use std::{env, fs, path::Path};

const SIDE: u32 = 128;

fn main() {
    let icon = "../assets/loginwiz.png";
    println!("cargo::rerun-if-changed={icon}");
    let icon = image::open(icon).unwrap().to_rgba8();
    let icon = image::imageops::thumbnail(&icon, SIDE, SIDE);
    // Blue, green, red and alpha, with the colors already multiplied by alpha.
    let pixels: Vec<u8> = icon
        .pixels()
        .flat_map(|pixel| {
            let [red, green, blue, alpha] = pixel.0;
            let part = |color: u8| (u16::from(color) * u16::from(alpha) / 255) as u8;
            [part(blue), part(green), part(red), alpha]
        })
        .collect();
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("icon"),
        pixels,
    )
    .unwrap();
}
