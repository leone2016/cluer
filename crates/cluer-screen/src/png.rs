//! Lectura de tamaño de imagen sin decodificarla, y tamaño con el que se envía al asistente.

/// Lado mayor con el que se envía la captura al asistente: se lee bien el texto y la imagen
/// pesa ~6 veces menos que a resolución Retina completa (menos tokens y menos espera).
pub(crate) const MAX_SIDE: u32 = 1600;
/// Calidad JPEG (0–100) de la captura enviada.
pub(crate) const JPEG_QUALITY: u8 = 75;

/// Ancho/alto de un JPEG: busca el marcador `SOFn` (baseline o progresivo).
pub(crate) fn jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut i = 2;
    loop {
        if *bytes.get(i)? != 0xFF {
            return None;
        }
        let marker = *bytes.get(i + 1)?;
        let len = usize::from(u16::from_be_bytes([*bytes.get(i + 2)?, *bytes.get(i + 3)?]));
        let is_sof = matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
        if is_sof {
            let h = u16::from_be_bytes([*bytes.get(i + 5)?, *bytes.get(i + 6)?]);
            let w = u16::from_be_bytes([*bytes.get(i + 7)?, *bytes.get(i + 8)?]);
            return Some((u32::from(w), u32::from(h)));
        }
        i += 2 + len;
    }
}

/// Lee ancho/alto de la cabecera IHDR de un PNG.
pub(crate) fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIG: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.get(..8)? != SIG || bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
    let h = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
    Some((w, h))
}

#[cfg(test)]
mod tests {
    use super::dimensions;

    fn header(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend_from_slice(&w.to_be_bytes());
        b.extend_from_slice(&h.to_be_bytes());
        b
    }

    #[test]
    fn reads_jpeg_sof_after_other_segments() {
        // SOI, APP0 (len 4), DHT (len 2: se salta), SOF0 con alto 900 y ancho 1600.
        let jpeg = [
            0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, 0xFF, 0xC4, 0x00, 0x02, 0xFF, 0xC0, 0x00, 0x11,
            0x08, 0x03, 0x84, 0x06, 0x40,
        ];
        assert_eq!(super::jpeg_dimensions(&jpeg), Some((1600, 900)));
        assert_eq!(super::jpeg_dimensions(b"\x89PNG"), None);
        assert_eq!(super::jpeg_dimensions(&[0xFF, 0xD8, 0x00]), None);
        assert_eq!(super::jpeg_dimensions(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00]), None);
    }

    #[test]
    fn reads_ihdr() {
        assert_eq!(dimensions(&header(1920, 1080)), Some((1920, 1080)));
    }

    #[test]
    fn rejects_non_png_and_truncated() {
        assert_eq!(dimensions(b"GIF89a"), None);
        assert_eq!(dimensions(&header(1, 1)[..20]), None);
        let mut bad = header(1, 1);
        bad[12] = b'X';
        assert_eq!(dimensions(&bad), None);
    }
}
