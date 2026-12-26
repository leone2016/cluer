use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
}

impl ImageFormat {
    pub fn mime(&self) -> &'static str {
        match self {
            ImageFormat::Png => "image/png",
            ImageFormat::Jpeg => "image/jpeg",
        }
    }
}

/// Qué capturar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureTarget {
    /// Pantalla donde está el cursor (comportamiento por defecto de "Ask").
    ActiveDisplay,
    /// Pantalla concreta por índice.
    Display(u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Screenshot {
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
    pub taken_at: SystemTime,
}

/// Imagen ya decodificada (RGBA, 4 bytes por píxel, filas seguidas) para mostrarla.
#[derive(Clone, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Sin volcar los píxeles al log.
impl std::fmt::Debug for RgbaImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "RgbaImage({}x{})", self.width, self.height)
    }
}

#[cfg(test)]
mod tests {
    use super::{ImageFormat, RgbaImage};

    #[test]
    fn rgba_debug_has_no_pixels() {
        let i = RgbaImage { width: 2, height: 1, pixels: vec![0; 8] };
        assert_eq!(format!("{i:?}"), "RgbaImage(2x1)");
    }

    #[test]
    fn mime_types() {
        assert_eq!(ImageFormat::Png.mime(), "image/png");
        assert_eq!(ImageFormat::Jpeg.mime(), "image/jpeg");
    }
}
