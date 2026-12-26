//! Permisos: qué necesita cada función, cómo explicarlo y qué botón ofrecer.

use std::fmt::Write as _;

use cluer_domain::ports::{Permission, PermissionChecker, PermissionStatus};

/// Qué puede hacer la persona con un permiso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionAction {
    /// Mostrar el aviso del sistema (aún no se preguntó).
    Request,
    /// Ya se rechazó: solo se puede dar en Ajustes.
    OpenSettings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionRow {
    pub permission: Permission,
    pub status: PermissionStatus,
    pub label: &'static str,
    pub why: &'static str,
    pub state: &'static str,
    pub action: Option<PermissionAction>,
}

pub fn label(p: Permission) -> &'static str {
    match p {
        Permission::Microphone => "Micrófono",
        Permission::ScreenRecording => "Grabación de pantalla",
        Permission::SystemAudio => "Audio del sistema",
    }
}

fn why(p: Permission) -> &'static str {
    match p {
        Permission::Microphone => "Para transcribir lo que dices (Yo).",
        Permission::ScreenRecording => "Para que el asistente vea tu pantalla al preguntar.",
        Permission::SystemAudio => "Para transcribir lo que dicen los demás (Ellos).",
    }
}

fn state(s: PermissionStatus) -> &'static str {
    match s {
        PermissionStatus::Granted => "Concedido",
        PermissionStatus::Denied => "Denegado",
        PermissionStatus::NotDetermined => "Sin preguntar",
        PermissionStatus::Unknown => "Se pide al iniciar la sesión",
        PermissionStatus::NotApplicable => "No hace falta",
    }
}

fn action(s: PermissionStatus) -> Option<PermissionAction> {
    match s {
        PermissionStatus::NotDetermined => Some(PermissionAction::Request),
        PermissionStatus::Denied | PermissionStatus::Unknown => Some(PermissionAction::OpenSettings),
        PermissionStatus::Granted | PermissionStatus::NotApplicable => None,
    }
}

/// Filas para la pantalla de permisos, en el orden del sistema.
pub fn rows(checker: &dyn PermissionChecker) -> Vec<PermissionRow> {
    checker
        .permissions()
        .into_iter()
        .map(|p| {
            let status = checker.status(p);
            PermissionRow {
                permission: p,
                status,
                label: label(p),
                why: why(p),
                state: state(status),
                action: action(status),
            }
        })
        .collect()
}

/// ¿Hay que enseñar la pantalla de permisos al arrancar?
pub fn needs_attention(rows: &[PermissionRow]) -> bool {
    rows.iter().any(|r| !r.status.usable())
}

/// Nombres de los permisos de `needs` que faltan.
fn blocked(checker: &dyn PermissionChecker, needs: &[Permission]) -> Vec<&'static str> {
    needs
        .iter()
        .filter(|p| checker.permissions().contains(p) && !checker.status(**p).usable())
        .map(|p| label(*p))
        .collect()
}

/// Aviso si a una función le falta un permiso (`None` = todo bien).
pub fn missing(checker: &dyn PermissionChecker, needs: &[Permission]) -> Option<String> {
    let blocked = blocked(checker, needs);
    (!blocked.is_empty())
        .then(|| format!("Falta el permiso de {}. Ábrelo en ▦ → Permisos.", blocked.join(" y ")))
}

/// Lo mismo para la terminal (`cluer-cli`), que no tiene menú ▦.
pub fn cli_warning(checker: &dyn PermissionChecker, needs: &[Permission]) -> Option<String> {
    let blocked = blocked(checker, needs);
    (!blocked.is_empty()).then(|| {
        format!("⚠ Falta el permiso de {}. Mira cómo darlo con: cluer-cli permisos", blocked.join(" y "))
    })
}

/// Dónde se da cada permiso a mano, según el sistema.
pub fn settings_path(platform: &str, p: Permission) -> &'static str {
    match (platform, p) {
        ("macos", Permission::Microphone) => "Ajustes del Sistema → Privacidad y seguridad → Micrófono",
        ("macos", Permission::ScreenRecording) => {
            "Ajustes del Sistema → Privacidad y seguridad → Grabación de pantalla y audio del sistema"
        }
        ("macos", Permission::SystemAudio) => {
            "Ajustes del Sistema → Privacidad y seguridad → Grabación de pantalla y audio del sistema \
             (sección «Solo audio del sistema»)"
        }
        ("windows", Permission::Microphone) => {
            "Configuración → Privacidad y seguridad → Micrófono (permitir a las apps de escritorio)"
        }
        _ => "Ajustes de privacidad del sistema",
    }
}

/// Informe para la terminal: estado de cada permiso y, si falta, por qué y cómo darlo.
pub fn report(checker: &dyn PermissionChecker) -> String {
    let rows = rows(checker);
    if rows.is_empty() {
        return "Este sistema no pide permisos a las apps.\n".into();
    }
    let mut out = String::new();
    for r in &rows {
        let (mark, how) = match (r.status, r.action) {
            (_, None) => ("✔", None),
            (PermissionStatus::Unknown, _) => ("•", Some("Si no funciona, dalo en")),
            (_, Some(PermissionAction::Request)) => {
                ("✘", Some("El sistema lo preguntará la primera vez que se use. Si no, ve a"))
            }
            (_, Some(PermissionAction::OpenSettings)) => ("✘", Some("Dalo en")),
        };
        let _ = writeln!(out, "{mark} {}: {}", r.label, r.state);
        if let Some(how) = how {
            let _ = writeln!(out, "    {}", r.why);
            let _ = writeln!(out, "    {how}: {}", settings_path(checker.platform(), r.permission));
        }
    }
    if checker.platform() == "macos" {
        out.push_str(
            "\nDesde la terminal, macOS da el permiso a la app de terminal (Terminal, iTerm…), \
             no a Cluer: actívalo para ella y vuelve a abrirla.\n",
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cluer_domain::AdapterError;

    #[derive(Debug)]
    struct Fake(Vec<(Permission, PermissionStatus)>);
    impl PermissionChecker for Fake {
        fn platform(&self) -> &'static str {
            "fake"
        }
        fn permissions(&self) -> Vec<Permission> {
            self.0.iter().map(|(p, _)| *p).collect()
        }
        fn status(&self, p: Permission) -> PermissionStatus {
            self.0.iter().find(|(q, _)| *q == p).map_or(PermissionStatus::NotApplicable, |(_, s)| *s)
        }
        fn request(&self, _p: Permission) -> Result<(), AdapterError> {
            Ok(())
        }
        fn open_settings(&self, _p: Permission) -> Result<(), AdapterError> {
            Ok(())
        }
    }

    fn mac(mic: PermissionStatus, screen: PermissionStatus) -> Fake {
        Fake(vec![
            (Permission::Microphone, mic),
            (Permission::SystemAudio, PermissionStatus::Unknown),
            (Permission::ScreenRecording, screen),
        ])
    }

    #[test]
    fn builds_rows_with_actions() {
        let f = mac(PermissionStatus::NotDetermined, PermissionStatus::Denied);
        let r = rows(&f);
        assert_eq!(r.len(), 3);
        assert_eq!(
            (r[0].label, r[0].state, r[0].action),
            ("Micrófono", "Sin preguntar", Some(PermissionAction::Request))
        );
        assert_eq!(r[1].action, Some(PermissionAction::OpenSettings));
        assert_eq!((r[2].state, r[2].action), ("Denegado", Some(PermissionAction::OpenSettings)));
        assert!(r[2].why.contains("pantalla"));
        assert!(needs_attention(&r));
        assert_eq!(f.platform(), "fake");
        assert!(f.request(Permission::Microphone).is_ok() && f.open_settings(Permission::Microphone).is_ok());
    }

    #[test]
    fn all_granted_needs_nothing() {
        let f = mac(PermissionStatus::Granted, PermissionStatus::Granted);
        let r = rows(&f);
        assert!(!needs_attention(&r));
        assert_eq!(r[0].action, None);
        assert_eq!(missing(&f, &[Permission::Microphone, Permission::ScreenRecording]), None);
        assert_eq!(state(PermissionStatus::NotApplicable), "No hace falta");
    }

    #[test]
    fn missing_lists_blocked_permissions() {
        let f = mac(PermissionStatus::Denied, PermissionStatus::NotDetermined);
        let m = missing(&f, &[Permission::Microphone, Permission::ScreenRecording]).unwrap();
        assert_eq!(m, "Falta el permiso de Micrófono y Grabación de pantalla. Ábrelo en ▦ → Permisos.");
        // Los permisos que el sistema no tiene no bloquean nada.
        assert_eq!(missing(&Fake(vec![]), &[Permission::Microphone]), None);
        let w = cli_warning(&f, &[Permission::Microphone]).unwrap();
        assert!(w.contains("Micrófono") && w.contains("cluer-cli permisos"), "{w}");
        assert_eq!(cli_warning(&f, &[]), None);
    }

    #[test]
    fn report_explains_how_to_fix() {
        let f = mac(PermissionStatus::Granted, PermissionStatus::Denied);
        let r = report(&f);
        assert!(r.contains("✔ Micrófono: Concedido"), "{r}");
        assert!(r.contains("✘ Grabación de pantalla: Denegado"), "{r}");
        assert!(r.contains("Dalo en: Ajustes de privacidad del sistema"), "{r}");
        assert!(r.contains("• Audio del sistema") && r.contains("Si no funciona"), "{r}");
        let fresh = mac(PermissionStatus::NotDetermined, PermissionStatus::Granted);
        assert!(report(&fresh).contains("preguntará la primera vez"));
        assert!(report(&Fake(vec![])).contains("no pide permisos"));
        assert!(settings_path("macos", Permission::Microphone).contains("Micrófono"));
        assert!(settings_path("macos", Permission::ScreenRecording).contains("Grabación de pantalla"));
        assert!(settings_path("macos", Permission::SystemAudio).contains("Solo audio"));
        assert!(settings_path("windows", Permission::Microphone).contains("Configuración"));
    }
}
