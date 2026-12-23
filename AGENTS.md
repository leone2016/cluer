# AGENTS.md: reglas para agentes de IA (y humanos)

Este archivo es la fuente de verdad para **cualquier** agente (Claude Code, Codex, Cursor, Copilot, Gemini, Aider…) que trabaje en Cluer. Las reglas no son sugerencias: `cargo xtask ci` las hace cumplir y bloquea el commit/push si se rompen.

## Antes de dar una tarea por terminada
```bash
cargo xtask ci        # fmt + clippy -D warnings + tamaño + arquitectura + tests con cobertura ≥ 90 %
```
Si falla, **arréglalo**. No desactives reglas ni añadas `#[allow(...)]` para que pase (ver "Excepciones").

## Reglas duras (las verifica la máquina)
| Regla | Límite | Dónde se define | Qué hacer si se rompe |
|---|---|---|---|
| Líneas por archivo `.rs` | **≤ 800** | `xtask/src/limits.rs` | Dividir en submódulos |
| Líneas por función | **≤ 200** | `clippy.toml` (`too-many-lines-threshold`) | Extraer funciones |
| Cobertura de líneas | **≥ 90 %** | `xtask/src/limits.rs` | Escribir tests, no excluir archivos |
| Lints | 0 warnings | `[workspace.lints]` en `Cargo.toml` | Corregir el código |
| Formato | `rustfmt` | `rustfmt.toml` | `cargo fmt --all` |
| Dependencias entre capas | ver tabla | `xtask/src/arch.rs` | Mover el código a la capa correcta |

### Prohibido en código de producción (permitido en `#[cfg(test)]`)
`unwrap()`, `expect()`, `panic!`, `todo!`, `unimplemented!`, `dbg!`, `println!`/`eprintln!` (usa `tracing`), indexado que puede hacer panic (`v[i]`, `&s[a..b]`: usa `.get()`).
Cada bloque `unsafe` lleva un comentario `// SAFETY:` que explica por qué es correcto.

## Arquitectura (resumen; detalle en `docs/ARQUITECTURA.md`)
```
cluer-domain  ←  cluer-application  ←  cluer-ui  ←  apps/cluer (composition root)
      ↑
adaptadores: cluer-cloak, cluer-audio, cluer-screen, cluer-stt, cluer-llm, cluer-storage, cluer-secrets
```
1. `cluer-domain` no depende de ningún crate interno ni de APIs de sistema operativo.
2. Los adaptadores sólo dependen de `cluer-domain`.
3. Sólo `apps/cluer` conoce las implementaciones concretas.
4. Código de plataforma en **archivos separados** (`macos.rs`, `windows.rs`, `linux.rs` o `linux/{x11,wayland}.rs`) con `#[cfg(target_os = ...)]`, y sus dependencias en `[target.'cfg(...)'.dependencies]`.
5. Todo puerto (trait) exige `Debug + Send + Sync`.
6. Crate nuevo → añadirlo a `ALLOWED` en `xtask/src/arch.rs` (si no, el check falla).
7. Secretos (API keys): siempre como `Secret` y guardados con `SecretStore` (llavero del SO). Nunca en archivos, logs, `Debug` ni en el binario. Nuevo proveedor de transcripción: ver `docs/TRANSCRIPCION.md`.

## Tests y cobertura
- Toda lógica nueva lleva tests unitarios en el mismo archivo (`#[cfg(test)] mod tests`).
- Prueba los casos de uso con **fakes** de los puertos (ver `cluer-application/src/use_cases/*.rs`).
- Los únicos archivos excluidos de cobertura son el *glue* de SO/UI (`COVERAGE_IGNORE` en `xtask/src/limits.rs`). **Esos archivos no deben contener lógica**: si hay algo calculable (parsear, convertir, decidir), sácalo a un módulo común y testéalo (ejemplo: `pcm_process.rs::decode_s16le`, `png.rs`).
- Lo que no se puede testear automáticamente se verifica con las checklists de `docs/ROADMAP.md`.

## Excepciones
Un `#[allow(clippy::...)]` sólo se acepta si:
1. es local (sobre el ítem, nunca a nivel de crate salvo `xtask`/glue de FFI ya existente),
2. lleva un comentario con el motivo, y
3. no se refiere a `too_many_lines`, `unwrap_used`, `expect_used` ni `panic`.

Nunca subas los límites de `limits.rs` / `clippy.toml` ni amplíes `COVERAGE_IGNORE` sin que lo pida explícitamente una persona.

## Flujo de trabajo
1. Lee `docs/ROADMAP.md` y trabaja en **una** casilla cada vez.
2. Implementa con tests → `cargo xtask ci`.
3. Marca la casilla `- [x]` en el roadmap en el mismo cambio.
4. Commits pequeños; los hooks (`pre-commit` = quick, `pre-push` = ci) se instalan con `cargo xtask hooks`.

## Comandos
| Comando | Uso |
|---|---|
| `cargo xtask quick` | Mientras desarrollas (sin tests) |
| `cargo xtask test` | Sólo tests |
| `cargo xtask coverage` | Tests con umbral de cobertura |
| `cargo xtask ci` | Antes de terminar / commit / push |
| `cargo xtask package` | Build de release; ejecuta `ci` antes y aborta si falla |
| `CLUER_WITH_GTK=1 cargo xtask ci` | Incluye `cluer-ui` y `apps/cluer` (requiere GTK4) |
