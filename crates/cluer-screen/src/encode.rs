//! Píxeles en crudo → JPEG para el asistente (lo usa la captura de Windows, que da BGRA).
//! Mismo tamaño y calidad que en macOS ([`MAX_SIDE`], [`JPEG_QUALITY`]).

use std::time::SystemTime;

use cluer_domain::{
    AdapterError,
    model::{ImageFormat, Screenshot},
};
use image::{RgbImage, codecs::jpeg::JpegEncoder, imageops::FilterType};

use crate::png::{JPEG_QUALITY, MAX_SIDE};

/// Tamaño final: el lado mayor como mucho `max`, sin deformar y sin agrandar.
pub(crate) fn fit(width: u32, height: u32, max: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= max || longest == 0 {
        return (width, height);
    }
    let scale = |side: u32| {
        u32::try_from(u64::from(side) * u64::from(max) / u64::from(longest)).unwrap_or(max).max(1)
    };
    (scale(width), scale(height))
}

/// BGRA (4 bytes por píxel, filas de arriba abajo, sin relleno) → RGB.
pub(crate) fn bgra_to_rgb(bgra: &[u8]) -> Vec<u8> {
    bgra.chunks_exact(4)
        .flat_map(|p| [p.get(2).copied(), p.get(1).copied(), p.first().copied()])
        .flatten()
        .collect()
}

/// Captura BGRA → JPEG reducido.
pub(crate) fn bgra_to_jpeg(bgra: &[u8], width: u32, height: u32) -> Result<Screenshot, AdapterError> {
    let bad = || AdapterError::Backend(format!("captura de tamaño inesperado ({width}×{height})"));
    let expected = usize::try_from(u64::from(width) * u64::from(height) * 4).map_err(|_| bad())?;
    if width == 0 || height == 0 || bgra.len() != expected {
        return Err(bad());
    }
    let full = RgbImage::from_raw(width, height, bgra_to_rgb(bgra)).ok_or_else(bad)?;
    let (w, h) = fit(width, height, MAX_SIDE);
    let img = if (w, h) == (width, height) {
        full
    } else {
        image::imageops::resize(&full, w, h, FilterType::Triangle)
    };
    let mut bytes = vec![];
    JpegEncoder::new_with_quality(&mut bytes, JPEG_QUALITY)
        .encode_image(&img)
        .map_err(|e| AdapterError::Backend(format!("no se pudo comprimir la captura: {e}")))?;
    Ok(Screenshot { format: ImageFormat::Jpeg, width: w, height: h, bytes, taken_at: SystemTime::now() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::png::jpeg_dimensions;

    #[test]
    fn sizes_fit_without_distortion() {
        assert_eq!(fit(3840, 2160, 1600), (1600, 900));
        assert_eq!(fit(1080, 1920, 1600), (900, 1600));
        assert_eq!(fit(1280, 720, 1600), (1280, 720), "no se agranda");
        assert_eq!(fit(10_000, 1, 1600), (1600, 1), "nunca 0");
        assert_eq!(fit(0, 0, 1600), (0, 0));
    }

    #[test]
    fn bgra_becomes_rgb() {
        assert_eq!(bgra_to_rgb(&[1, 2, 3, 255, 10, 20, 30, 0]), [3, 2, 1, 30, 20, 10]);
        assert_eq!(bgra_to_rgb(&[1, 2, 3]), Vec::<u8>::new(), "un píxel incompleto se ignora");
    }

    #[test]
    fn captures_become_small_jpegs() {
        let (w, h) = (3200, 1800);
        let bgra: Vec<u8> = (0..w * h).flat_map(|i| [(i % 251) as u8, 80, 200, 255]).collect();
        let shot = bgra_to_jpeg(&bgra, w, h).unwrap();
        assert_eq!((shot.width, shot.height, shot.format), (1600, 900, ImageFormat::Jpeg));
        assert_eq!(jpeg_dimensions(&shot.bytes), Some((1600, 900)));
        let small = bgra_to_jpeg(&[0, 0, 255, 255].repeat(4), 2, 2).unwrap();
        assert_eq!((small.width, small.height), (2, 2));
        assert!(matches!(bgra_to_jpeg(&[0; 12], 2, 2), Err(AdapterError::Backend(_))));
        assert!(bgra_to_jpeg(&[], 0, 0).is_err());
    }
}
