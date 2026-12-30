use flate2::read::ZlibDecoder;
use gpui::RenderImage;
use image::{Delay, Frame, RgbaImage};
use std::{io::Read, sync::Arc};

pub struct Cursor {
    pub path: &'static str,
    pub labels: [&'static str; 4],
    packed: [&'static [u8]; 2],
}

include!(concat!(env!("OUT_DIR"), "/files.rs"));

impl Cursor {
    pub fn bytes(&self, variant: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        ZlibDecoder::new(self.packed[variant])
            .read_to_end(&mut bytes)
            .unwrap();
        bytes
    }

    // Only decode the project's own embedded CUR/ANI layout from build_windows.py.
    pub fn preview(&self, variant: usize) -> Arc<RenderImage> {
        let bytes = self.bytes(variant);
        let mut frames = Vec::new();
        if bytes.starts_with(b"RIFF") {
            let delay = Delay::from_numer_denom_ms(word(&bytes, 48) * 1000, 60);
            let mut pos = 68;
            while pos < bytes.len() {
                let len = word(&bytes, pos + 4) as usize;
                frames.push(Frame::from_parts(bitmap(&bytes[pos + 8..]), 0, 0, delay));
                pos += 8 + len + len % 2;
            }
        } else {
            frames.push(Frame::new(bitmap(&bytes)));
        }
        Arc::new(RenderImage::new(frames))
    }
}

fn word(data: &[u8], pos: usize) -> u32 {
    u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap())
}

fn bitmap(cur: &[u8]) -> RgbaImage {
    // The first entry is the largest. GPUI expects BGRA, top row first.
    let size = cur[6] as u32;
    let offset = word(cur, 18) as usize + 40;
    let end = offset + (size * size * 4) as usize;
    let mut pixels = RgbaImage::from_raw(size, size, cur[offset..end].to_vec()).unwrap();
    image::imageops::flip_vertical_in_place(&mut pixels);
    pixels
}

#[test]
fn all_previews_match_the_embedded_files() {
    assert_eq!(FILES.len(), 46);
    for cursor in FILES {
        for variant in 0..2 {
            let preview = cursor.preview(variant);
            assert_eq!(preview.frame_count() > 1, cursor.path.ends_with(".ani"));
            for index in 0..preview.frame_count() {
                assert!(
                    preview
                        .as_bytes(index)
                        .unwrap()
                        .chunks_exact(4)
                        .any(|px| px[3] > 0)
                );
                if preview.frame_count() > 1 {
                    assert!(std::time::Duration::from(preview.delay(index)).as_millis() > 0);
                }
            }
        }
    }
}
