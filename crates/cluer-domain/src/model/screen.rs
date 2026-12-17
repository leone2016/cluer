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

#[cfg(test)]
mod tests {
    use super::ImageFormat;

    #[test]
    fn mime_types() {
        assert_eq!(ImageFormat::Png.mime(), "image/png");
        assert_eq!(ImageFormat::Jpeg.mime(), "image/jpeg");
    }
}
