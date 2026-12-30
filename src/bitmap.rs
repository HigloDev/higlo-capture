//! The editor owns top-down Win32 pixels. Coordinates outside the crop belong to
//! the editor only. The bytes in a Frame are tightly packed and start at (0, 0).
use crate::Res;
use std::io::Write;

#[derive(Clone, Debug)]
pub struct Frame {
    columns: u32,
    pub(crate) bgra: Vec<u8>,
}

impl Frame {
    pub fn from_dib(width: i32, height: i32, bytes: Vec<u8>) -> Res<Self> {
        let count = i64::from(width) * i64::from(height);
        if width < 1 || height < 1 || count > 100_000_000 || bytes.len() != count as usize * 4 {
            return Err("像素数量与图像尺寸不符。".into());
        }
        Ok(Self {
            columns: width as u32,
            bgra: bytes,
        })
    }

    pub fn width(&self) -> u32 {
        self.columns
    }

    pub fn stride(&self) -> usize {
        self.columns as usize * 4
    }

    pub fn height(&self) -> u32 {
        (self.bgra.len() / self.stride()) as u32
    }

    /// Emit one scanline at a time. Screenshots have no transparency in
    /// normal use, but an imported frame can contain non-opaque pixels.
    pub fn encode_png(&self) -> Res<Vec<u8>> {
        let mut bytes = Vec::new();
        self.write_png(&mut bytes)
            .map_err(|e| format!("无法写入 PNG。{e}"))?;
        Ok(bytes)
    }

    fn write_png(&self, sink: impl Write) -> Result<(), png::EncodingError> {
        let pixels = self.bgra.as_chunks::<4>().0;
        let alpha = pixels.iter().any(|px| px[3] != u8::MAX);
        let mut format = png::Info::with_size(self.width(), self.height());
        format.bit_depth = png::BitDepth::Eight;
        format.color_type = if alpha {
            png::ColorType::Rgba
        } else {
            png::ColorType::Rgb
        };
        let mut encoding = png::Encoder::with_info(sink, format)?;
        encoding.set_compression(png::Compression::Fast);
        let mut output = encoding.write_header()?;
        let mut lines = output.stream_writer_with_size(64 * 1024)?;
        let mut row = Vec::with_capacity(self.stride());
        for input in pixels.chunks_exact(self.width() as usize) {
            row.clear();
            if alpha {
                row.extend(input.iter().flat_map(|&[b, g, r, a]| [r, g, b, a]));
            } else {
                row.extend(rgb_bytes(input));
            }
            lines.write_all(&row)?;
        }
        lines.finish()?;
        output.finish()
    }

    pub fn rgb(&self) -> Vec<u8> {
        rgb_bytes(self.bgra.as_chunks::<4>().0).collect()
    }
}

fn rgb_bytes(row: &[[u8; 4]]) -> impl Iterator<Item = u8> + '_ {
    row.iter().flat_map(|&[b, g, r, _]| [r, g, b])
}

#[cfg(test)]
pub fn decode_fixture(bytes: &[u8]) -> Frame {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().unwrap();
    let mut output = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut output).unwrap();
    output.truncate(info.buffer_size());
    let pixels = match info.color_type {
        png::ColorType::Rgba => {
            for px in output.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
            }
            output
        }
        png::ColorType::Rgb => output
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [b, g, r, 255])
            .collect(),
        other => panic!("unexpected PNG color format {other:?}"),
    };
    Frame::from_dib(info.width as i32, info.height as i32, pixels).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_malformed_surfaces() {
        for (w, h) in [(0, 1), (-1, -1), (2, 2), (i32::MAX, i32::MAX)] {
            assert!(Frame::from_dib(w, h, vec![0; 4]).is_err());
        }
    }

    #[test]
    fn png_has_correct_channel_order_and_alpha() {
        let frame = Frame::from_dib(1, 2, vec![200, 30, 7, 255, 5, 10, 15, 128]).unwrap();
        let raw = frame.encode_png().unwrap();
        let mut input = png::Decoder::new(std::io::Cursor::new(raw))
            .read_info()
            .unwrap();
        let mut result = [0; 8];
        input.next_frame(&mut result).unwrap();
        assert_eq!(result, [7, 30, 200, 255, 15, 10, 5, 128]);
    }

    #[test]
    fn opaque_rows_use_rgb_and_a_transparent_last_pixel_keeps_alpha() {
        let mut pixels = Vec::new();
        for n in 0..66_049usize {
            pixels.extend([n as u8, (n / 257) as u8, (n % 157) as u8, 255]);
        }
        for opacity in [255, 0, 203] {
            *pixels.last_mut().unwrap() = opacity;
            let source = Frame::from_dib(257, 257, pixels.clone()).unwrap();
            let packed = source.encode_png().unwrap();
            let view = png::Decoder::new(std::io::Cursor::new(&packed))
                .read_info()
                .unwrap();
            let expected = if opacity == 255 {
                png::ColorType::Rgb
            } else {
                png::ColorType::Rgba
            };
            assert_eq!(view.info().color_type, expected);
            assert!(decode_fixture(&packed).bgra == pixels);
        }
    }

    #[test]
    fn encoder_propagates_an_output_error() {
        let source = Frame::from_dib(1, 1, vec![5, 4, 3, 255]).unwrap();
        let mut small = [0u8; 11];
        assert!(source.write_png(&mut small[..]).is_err());
        assert_eq!(source.rgb(), [3, 4, 5]);
    }
}
