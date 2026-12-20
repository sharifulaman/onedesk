//! H.264 encoding for screen streaming (software, OpenH264). Output is Annex-B, one access unit per
//! frame, which the viewer feeds to the browser engine's decoder.
use openh264::{encoder::{BitRate, Encoder, EncoderConfig, FrameRate, UsageType}, formats::{RgbSliceU8, YUVBuffer}, OpenH264API};

pub struct H264 { enc: Encoder }

impl H264 {
    pub fn new(fps: u32) -> Result<Self, String> {
        let config = EncoderConfig::new()
            .usage_type(UsageType::ScreenContentRealTime)
            .bitrate(BitRate::from_bps(8_000_000))
            .max_frame_rate(FrameRate::from_hz(fps.max(1) as f32));
        Ok(Self { enc: Encoder::with_api_config(OpenH264API::from_source(), config).map_err(|e| e.to_string())? })
    }
    /// `rgb` is `w * h * 3` bytes; both sides must be even. An empty result means the encoder skipped the frame.
    pub fn encode(&mut self, rgb: &[u8], w: usize, h: usize) -> Result<Vec<u8>, String> {
        if w < 2 || h < 2 || w % 2 != 0 || h % 2 != 0 || rgb.len() != w * h * 3 { return Err("bad frame size".into()); }
        let yuv = YUVBuffer::from_rgb8_source(RgbSliceU8::new(rgb, (w, h)));
        Ok(self.enc.encode(&yuv).map_err(|e| e.to_string())?.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// NAL unit types in an Annex-B buffer.
    fn nals(b: &[u8]) -> Vec<u8> { b.windows(4).filter(|w| w[..3] == [0, 0, 1]).map(|w| w[3] & 0x1f).collect() }
    #[test]
    fn first_frame_is_a_keyframe() {
        let mut e = H264::new(15).unwrap();
        let grey = vec![128u8; 64 * 64 * 3];
        let first = e.encode(&grey, 64, 64).unwrap();
        assert_eq!(&first[..4], &[0, 0, 0, 1]);
        assert!(nals(&first).contains(&7) && nals(&first).contains(&5), "{:?}", nals(&first));
        assert!(!nals(&e.encode(&grey, 64, 64).unwrap()).contains(&5));
        assert!(e.encode(&grey, 63, 64).is_err());
    }
}
