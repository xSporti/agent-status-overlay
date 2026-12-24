//! The program icon, computed instead of shipped as a file: two white cards on a blue tile.

/// One icon image in the format Windows expects inside an .ico file and in
/// `CreateIconFromResourceEx`: header, BGRA rows from the bottom up, empty mask.
pub fn image(size: u32) -> Vec<u8> {
    let mask = (size.div_ceil(32) * 4 * size) as usize;
    let mut data = Vec::with_capacity((40 + size * size * 4) as usize + mask);
    data.extend(40u32.to_le_bytes());
    data.extend(size.to_le_bytes());
    data.extend((size * 2).to_le_bytes()); // Height of image and mask together.
    data.extend(1u16.to_le_bytes());
    data.extend(32u16.to_le_bytes());
    data.extend([0; 24]);
    for y in (0..size).rev() {
        for x in 0..size {
            data.extend(pixel(x, y, size));
        }
    }
    data.resize(data.len() + mask, 0);
    data
}

/// A complete .ico file with the usual sizes.
pub fn file() -> Vec<u8> {
    const SIZES: [u32; 5] = [16, 24, 32, 48, 64];
    let images = SIZES.map(image);
    let mut file = Vec::new();
    for value in [0, 1, SIZES.len() as u16] {
        file.extend(value.to_le_bytes());
    }
    let mut offset = 6 + 16 * SIZES.len() as u32;
    for (size, image) in SIZES.iter().zip(&images) {
        file.extend([*size as u8, *size as u8, 0, 0]);
        file.extend(1u16.to_le_bytes());
        file.extend(32u16.to_le_bytes());
        file.extend((image.len() as u32).to_le_bytes());
        file.extend(offset.to_le_bytes());
        offset += image.len() as u32;
    }
    file.extend(images.concat());
    file
}

/// Color as BGRA, averaged over 8 x 8 points for smooth edges.
fn pixel(x: u32, y: u32, size: u32) -> [u8; 4] {
    const POINTS: u32 = 8;
    let (mut tile, mut card) = (0, 0);
    for index in 0..POINTS * POINTS {
        let place = |cell: u32, step: u32| (cell as f32 + (step as f32 + 0.5) / POINTS as f32) / size as f32;
        let point = (place(x, index % POINTS), place(y, index / POINTS));
        if inside(point, (0.03, 0.03, 0.97, 0.97), 0.22) {
            tile += 1;
            card += u32::from(inside(point, (0.2, 0.23, 0.8, 0.45), 0.07) || inside(point, (0.2, 0.55, 0.8, 0.77), 0.07));
        }
    }
    let blend = |color: u32| ((color * (tile - card) + 255 * card) / tile.max(1)) as u8;
    [blend(0xe0), blend(0x6c), blend(0x0a), (tile * 255 / (POINTS * POINTS)) as u8]
}

/// Whether a point lies in a rectangle (left, top, right, bottom) with round corners.
fn inside((x, y): (f32, f32), (left, top, right, bottom): (f32, f32, f32, f32), radius: f32) -> bool {
    let dx = x - x.clamp(left + radius, right - radius);
    let dy = y - y.clamp(top + radius, bottom - radius);
    dx * dx + dy * dy <= radius * radius
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_directory_points_at_the_images() {
        let file = file();
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        let mut end = 6 + 16 * 5;
        for entry in 0..5 {
            let at = 6 + 16 * entry;
            assert_eq!(number(at + 12), end);
            assert_eq!(number(end + 4), usize::from(file[at]));
            end += number(at + 8);
        }
        assert_eq!(end, file.len());
    }

    #[test]
    fn corners_are_clear_and_cards_white() {
        assert_eq!(pixel(0, 0, 32)[3], 0);
        assert_eq!(pixel(16, 11, 32), [255; 4]);
        assert_eq!(pixel(16, 16, 32), [0xe0, 0x6c, 0x0a, 255]);
    }
}
