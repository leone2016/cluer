//! Permisos: qué necesita cada función, cómo explicarlo y qué botón ofrecer.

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

/// Aviso si a una función le falta un permiso (`None` = todo bien).
pub fn missing(checker: &dyn PermissionChecker, needs: &[Permission]) -> Option<String> {
    let blocked: Vec<&str> = needs
        .iter()
        .filter(|p| checker.permissions().contains(p) && !checker.status(**p).usable())
        .map(|p| label(*p))
        .collect();
    (!blocked.is_empty())
        .then(|| format!("Falta el permiso de {}. Ábrelo en ▦ → Permisos.", blocked.join(" y ")))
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
    }
}
