//! Versión de Cluer: la fecha y hora (UTC) del release, en el tag `vcluer-AAAA-MM-DD-HH.MM.SS`.
//!
//! Git no admite `:` en un tag, por eso la hora va con puntos. De esa única fecha salen todas las
//! formas que pide cada sistema:
//!
//! | Para                         | Ejemplo                       |
//! |------------------------------|-------------------------------|
//! | tag y nombre visible         | `vcluer-2026-12-30-08.30.00` |
//! | macOS `CFBundleShortVersion` | `2026.12.30`                  |
//! | macOS `CFBundleVersion`      | `20261230.83000`              |
//! | Windows (4 números ≤ 65535)  | `2026.12.30.830`              |
//! | nombre de los instaladores   | `cluer-2026-12-30-08.30.00-…` |
//!
//! Las formas numéricas crecen con la fecha, así que una versión más nueva siempre es mayor.

const PREFIX: &str = "vcluer-";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Version {
    year: u32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
}

fn days_in(year: u32, month: u32) -> u32 {
    match month {
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn number(s: &str, len: usize) -> Option<u32> {
    (s.len() == len && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}

impl Version {
    /// `vcluer-AAAA-MM-DD-HH.MM.SS` → versión, comprobando que la fecha existe.
    pub(crate) fn parse(tag: &str) -> Result<Self, String> {
        let bad = || format!("«{tag}» no es un tag de versión: se espera {PREFIX}AAAA-MM-DD-HH.MM.SS (UTC)");
        let rest = tag.strip_prefix(PREFIX).ok_or_else(bad)?;
        let (date, time) = rest.rsplit_once('-').ok_or_else(bad)?;
        let dates: Vec<&str> = date.split('-').collect();
        let times: Vec<&str> = time.split('.').collect();
        let field = |parts: &[&str], i: usize, len: usize| parts.get(i).and_then(|x| number(x, len));
        let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
            field(&dates, 0, 4),
            field(&dates, 1, 2),
            field(&dates, 2, 2),
            field(&times, 0, 2),
            field(&times, 1, 2),
            field(&times, 2, 2),
        ) else {
            return Err(bad());
        };
        let v = Self { year, month, day, hour, minute, second };
        let valid = dates.len() == 3
            && times.len() == 3
            && (2000..=9999).contains(&year)
            && (1..=12).contains(&month)
            && (1..=days_in(year, month)).contains(&day)
            && hour < 24
            && minute < 60
            && second < 60;
        if valid { Ok(v) } else { Err(bad()) }
    }

    /// La versión de un instante (segundos desde 1970, UTC).
    pub(crate) fn at(unix: u64) -> Self {
        let secs = unix % 86_400;
        // Días → fecha civil (algoritmo de Howard Hinnant, sin calendario externo).
        let days = i64::try_from(unix / 86_400).unwrap_or(0) + 719_468;
        let era = days.div_euclid(146_097);
        let doe = days.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        let small = |n: i64| u32::try_from(n).unwrap_or(0);
        let small_u = |n: u64| u32::try_from(n).unwrap_or(0);
        Self {
            year: small(year),
            month: small(month),
            day: small(day),
            hour: small_u(secs / 3600),
            minute: small_u(secs % 3600 / 60),
            second: small_u(secs % 60),
        }
    }

    pub(crate) fn tag(&self) -> String {
        let Self { year, month, day, hour, minute, second } = self;
        format!("{PREFIX}{year:04}-{month:02}-{day:02}-{hour:02}.{minute:02}.{second:02}")
    }

    /// La versión en los nombres de archivo: el tag sin el prefijo.
    pub(crate) fn file_version(&self) -> String {
        self.tag().trim_start_matches(PREFIX).to_owned()
    }

    /// Nombre de un instalador: `cluer-<versión>-<sistema y arquitectura>.<extensión>`.
    pub(crate) fn file_name(&self, platform: &str, extension: &str) -> String {
        format!("cluer-{}-{platform}.{extension}", self.file_version())
    }

    pub(crate) fn mac_short(&self) -> String {
        format!("{}.{}.{}", self.year, self.month, self.day)
    }

    pub(crate) fn mac_build(&self) -> String {
        let Self { year, month, day, hour, minute, second } = self;
        format!("{year}{month:02}{day:02}.{}", hour * 10_000 + minute * 100 + second)
    }

    pub(crate) fn windows(&self) -> String {
        format!("{}.{}.{}.{}", self.year, self.month, self.day, self.hour * 100 + self.minute)
    }

    /// Líneas `CLAVE=valor` para `$GITHUB_ENV` (y para leerlas a mano).
    pub(crate) fn env_lines(&self) -> String {
        format!(
            "CLUER_VERSION={}\nCLUER_FILE_VERSION={}\nCLUER_MAC_SHORT={}\nCLUER_MAC_BUILD={}\nCLUER_WIN_VERSION={}\n",
            self.tag(),
            self.file_version(),
            self.mac_short(),
            self.mac_build(),
            self.windows()
        )
    }
}

/// La versión de ahora mismo.
pub(crate) fn now() -> Version {
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    Version::at(unix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_round_trip_and_give_every_form() {
        let v = Version::parse("vcluer-2026-12-30-08.30.05").unwrap();
        assert_eq!(v.tag(), "vcluer-2026-12-30-08.30.05");
        assert_eq!(v.mac_short(), "2026.12.30");
        assert_eq!(v.mac_build(), "20261230.83005");
        assert_eq!(v.windows(), "2026.12.30.830");
        assert!(v.env_lines().contains("CLUER_VERSION=vcluer-2026-12-30-08.30.05\n"));
        assert!(v.env_lines().contains("CLUER_WIN_VERSION=2026.12.30.830\n"));
        assert!(v.env_lines().contains("CLUER_FILE_VERSION=2026-12-30-08.30.05\n"));
        assert_eq!(
            v.file_name("windows-x64-setup", "exe"),
            "cluer-2026-12-30-08.30.05-windows-x64-setup.exe"
        );
    }

    #[test]
    fn bad_tags_are_refused() {
        for t in [
            "v1.0.0",
            "vcluer-2026-12-30-08:30:00",
            "vcluer-2026-12-30",
            "vcluer-2026-13-01-00.00.00",
            "vcluer-2026-02-29-00.00.00",
            "vcluer-2026-04-31-00.00.00",
            "vcluer-2026-12-30-24.00.00",
            "vcluer-2026-12-30-08.60.00",
            "vcluer-2026-12-30-08.30.60",
            "vcluer-2026-12-3-08.30.00",
            "vcluer-2026-12-30-08.30.00.1",
            "vcluer-2026-12-30-1-08.30.00",
            "vcluer-1999-12-30-08.30.00",
            "vcluer-2026-12-30-+8.30.00",
        ] {
            assert!(Version::parse(t).is_err(), "{t}");
        }
        assert!(Version::parse("vcluer-2028-02-29-00.00.00").is_ok(), "bisiesto");
        assert!(Version::parse("vcluer-2000-02-29-00.00.00").is_ok(), "bisiesto de 400");
        assert!(Version::parse("vcluer-2100-02-29-00.00.00").is_err(), "no bisiesto de 100");
        assert_eq!(days_in(2026, 12), 31);
    }

    #[test]
    fn instants_become_dates() {
        assert_eq!(Version::at(0).tag(), "vcluer-1970-01-01-00.00.00");
        // 2026-12-30T08:30:05Z
        assert_eq!(Version::at(1_798_619_405).tag(), "vcluer-2026-12-30-08.30.05");
        // 2028-02-29T23:59:59Z
        assert_eq!(Version::at(1_835_481_599).tag(), "vcluer-2028-02-29-23.59.59");
        assert!(Version::parse(&now().tag()).is_ok());
    }

    #[test]
    fn newer_is_bigger_in_every_numeric_form() {
        let a = Version::parse("vcluer-2026-12-30-08.30.05").unwrap();
        let b = Version::parse("vcluer-2026-12-30-09.05.00").unwrap();
        let c = Version::parse("vcluer-2027-01-01-00.00.00").unwrap();
        let nums = |s: String| s.split('.').map(|p| p.parse::<u64>().unwrap()).collect::<Vec<_>>();
        for (old, new) in [(a, b), (b, c)] {
            assert!(nums(old.mac_build()) < nums(new.mac_build()));
            assert!(nums(old.windows()) < nums(new.windows()));
            assert!(nums(old.mac_short()) <= nums(new.mac_short()));
        }
        assert!(nums(c.windows()).iter().all(|n| *n <= 65_535));
    }
}
