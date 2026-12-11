use x11rb::connection::Connection;
use x11rb::image::Image;

pub struct ScreenImage {
    pub width: usize,
    pub height: usize,
    pixels: Vec<u8>,
}

pub struct Crop {
    pub width: i32,
    pub height: i32,
    pub rgba: Vec<u8>,
}

impl ScreenImage {
    pub fn capture_x11() -> Result<Self, String> {
        let (connection, screen_number) =
            x11rb::connect(None).map_err(|error| format!("Could not connect to X11: {error}"))?;
        let screen = connection
            .setup()
            .roots
            .get(screen_number)
            .ok_or_else(|| "X11 did not provide a screen.".to_string())?;
        let width = screen.width_in_pixels;
        let height = screen.height_in_pixels;
        let (image, visual_id) = Image::get(&connection, screen.root, 0, 0, width, height)
            .map_err(|error| format!("Could not capture the X11 screen: {error}"))?;

        let visual = screen
            .allowed_depths
            .iter()
            .flat_map(|depth| depth.visuals.iter())
            .find(|visual| visual.visual_id == visual_id)
            .ok_or_else(|| "Could not determine the screen color format.".to_string())?;

        let mut pixels = Vec::with_capacity(usize::from(width) * usize::from(height) * 4);
        for y in 0..height {
            for x in 0..width {
                let pixel = image.get_pixel(x, y);
                let red = channel(pixel, visual.red_mask)?;
                let green = channel(pixel, visual.green_mask)?;
                let blue = channel(pixel, visual.blue_mask)?;
                #[cfg(target_endian = "little")]
                pixels.extend_from_slice(&[blue, green, red, 255]);
                #[cfg(target_endian = "big")]
                pixels.extend_from_slice(&[255, red, green, blue]);
            }
        }

        Ok(Self {
            width: usize::from(width),
            height: usize::from(height),
            pixels,
        })
    }

    pub fn crop(&self, x: usize, y: usize, width: usize, height: usize) -> Option<Crop> {
        let right = x.checked_add(width)?;
        let bottom = y.checked_add(height)?;
        if width == 0 || height == 0 || right > self.width || bottom > self.height {
            return None;
        }

        let mut rgba = Vec::with_capacity(width.checked_mul(height)?.checked_mul(4)?);
        for row in y..bottom {
            for column in x..right {
                let index = (row * self.width + column) * 4;
                #[cfg(target_endian = "little")]
                rgba.extend_from_slice(&[
                    self.pixels[index + 2],
                    self.pixels[index + 1],
                    self.pixels[index],
                    self.pixels[index + 3],
                ]);
                #[cfg(target_endian = "big")]
                rgba.extend_from_slice(&[
                    self.pixels[index + 1],
                    self.pixels[index + 2],
                    self.pixels[index + 3],
                    self.pixels[index],
                ]);
            }
        }

        Some(Crop {
            width: i32::try_from(width).ok()?,
            height: i32::try_from(height).ok()?,
            rgba,
        })
    }

    pub fn cairo_pixels(&self) -> &[u8] {
        &self.pixels
    }
}

fn channel(pixel: u32, mask: u32) -> Result<u8, String> {
    if mask == 0 {
        return Err("The screen uses an unsupported color format.".to_string());
    }

    let shift = mask.trailing_zeros();
    let max_value = mask >> shift;
    Ok((((pixel & mask) >> shift) * 255 / max_value) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_converts_native_cairo_pixels_to_rgba() {
        let image = ScreenImage {
            width: 2,
            height: 2,
            pixels: vec![3, 2, 1, 255, 6, 5, 4, 255, 9, 8, 7, 255, 12, 11, 10, 255],
        };

        let crop = image.crop(1, 0, 1, 2).unwrap();
        assert_eq!(crop.rgba, [4, 5, 6, 255, 10, 11, 12, 255]);
    }

    #[test]
    fn crop_rejects_empty_or_out_of_bounds_regions() {
        let image = ScreenImage {
            width: 2,
            height: 2,
            pixels: vec![0; 16],
        };

        assert!(image.crop(0, 0, 0, 1).is_none());
        assert!(image.crop(1, 1, 2, 1).is_none());
    }

    #[test]
    fn channel_scales_visual_mask_values_to_eight_bits() {
        assert_eq!(channel(0x00ff_0000, 0x00ff_0000).unwrap(), 255);
        assert_eq!(channel(0x0008_0000, 0x00ff_0000).unwrap(), 8);
        assert!(channel(0, 0).is_err());
    }

    #[test]
    #[ignore = "requires an active X11 session"]
    fn captures_the_current_x11_screen() {
        let screen = ScreenImage::capture_x11().unwrap();
        assert!(screen.width > 0);
        assert!(screen.height > 0);
        assert_eq!(
            screen.cairo_pixels().len(),
            screen.width * screen.height * 4
        );
    }
}
