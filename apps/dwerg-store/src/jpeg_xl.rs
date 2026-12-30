//! JPEG XL, which is what the icons in Arch's AppStream catalog are and what the toolkit does not read.

use std::{fs::File, io::BufReader, path::Path};

use image::{DynamicImage, GrayAlphaImage, GrayImage, RgbImage, RgbaImage};
use jxl_oxide::{AllocTracker, EnumColourEncoding, JxlImage, JxlThreadPool, RenderingIntent};

/// How many bytes the decoder may have. It works in floats, and an icon of 512 pixels takes a few megabytes.
const MEMORY: usize = 32 << 20;
/// The longest side, in pixels.
const SIDE: u32 = 1024;

pub(crate) fn decode(file: &Path) -> Result<DynamicImage, String> {
    let input = BufReader::new(File::open(file).map_err(|error| error.to_string())?);
    let tracker = AllocTracker::with_limit(MEMORY);
    let builder = JxlImage::builder().pool(JxlThreadPool::none()).alloc_tracker(tracker);
    let mut image = builder.read(input).map_err(|error| error.to_string())?;
    let (width, height) = (image.width(), image.height());
    if width > SIDE || height > SIDE {
        return Err(format!("{width} by {height} pixels is no icon"));
    }
    if image.pixel_format().has_black() {
        return Err("it is in the colours of a printer".into());
    }
    image.request_color_encoding(EnumColourEncoding::srgb(RenderingIntent::Relative));
    let render = image.render_frame(0).map_err(|error| error.to_string())?;
    let mut stream = render.stream();
    let mut data = vec![0; width as usize * height as usize * stream.channels() as usize];
    stream.write_to_buffer(&mut data);
    let picture = match stream.channels() {
        1 => GrayImage::from_raw(width, height, data).map(Into::into),
        2 => GrayAlphaImage::from_raw(width, height, data).map(Into::into),
        3 => RgbImage::from_raw(width, height, data).map(Into::into),
        4 => RgbaImage::from_raw(width, height, data).map(Into::into),
        _ => None,
    };
    picture.ok_or_else(|| "it has other channels than a picture".into())
}
