# Cluer: roadmap por etapas

Marca cada casilla al completarla (`- [x]`). Cada etapa termina con un **criterio de aceptación** que se comprueba a mano.
Referencia funcional: [`referencia-cluely.md`](referencia-cluely.md). Arquitectura: [`ARQUITECTURA.md`](ARQUITECTURA.md). Agente continuo: [`LIVE.md`](LIVE.md).

Leyenda de plataformas: 🍎 macOS · 🪟 Windows · 🐧X Linux X11 · 🐧W Linux Wayland

---

## Etapa 0: Fundaciones (arquitectura limpia + calidad)

### 0.1 Arquitectura
- [x] Workspace Cargo con crates separados por capa y por pieza
- [x] `cluer-domain`: entidades (Session, Transcript, Mode, AudioFrame, Screenshot)
- [x] `cluer-domain`: puertos (`AudioSource`, `ScreenCapturer`, `WindowCloak`, `SpeechToText`, `LlmClient`, repositorios), todos `Debug + Send + Sync`
- [x] `cluer-application`: `SessionController`, `AskAssistant`, prompt builder, detector de preguntas
- [x] Verificación automática de dependencias entre capas (`cargo xtask arch`)

### 0.2 Lint y formato (ver `docs/CALIDAD.md`)
- [x] Lints centralizados en `[workspace.lints]` (clippy all + pedantic, sin unwrap/expect/panic, `unsafe` documentado)
- [x] `clippy.toml`: función ≤ **200** líneas, complejidad cognitiva ≤ 25, ≤ 6 argumentos
- [x] `cargo xtask size`: archivo ≤ **800** líneas
- [x] `rustfmt.toml` + `.editorconfig`
- [x] El código existente pasa `clippy -D warnings`

### 0.3 Tests y cobertura
- [x] `cargo-llvm-cov` con umbral **≥ 90 %** (`cargo xtask coverage`). Actual: 98,5 %
- [x] Exclusiones de cobertura explícitas y limitadas al *glue* de SO/UI (`xtask/src/limits.rs`)
- [x] Tests con fakes para todos los casos de uso y adaptadores comunes (36 tests)

### 0.4 Automatización
- [x] `cargo xtask {fmt,lint,size,arch,test,coverage,quick,ci,package,hooks}`
- [x] `cargo xtask package` ejecuta `ci` antes de compilar el release (no se empaqueta si falla)
- [x] Git inicializado + hooks: `pre-commit` → quick, `pre-push` → ci
- [x] GitHub Actions: matriz macOS / Windows / Ubuntu + job de cobertura
- [x] Primer commit
- [ ] Subir a GitHub (el primer run de CI compilará por fin los adaptadores de 🪟 y 🐧)
- [ ] Cuando GTK esté en CI: `CLUER_WITH_GTK=1` para lintear también `cluer-ui` y `apps/cluer`
- [ ] (Opcional) `cargo-deny` (licencias/vulnerabilidades) y `cargo-machete`

### 0.5 Agentes de IA
- [x] `AGENTS.md` (estándar abierto) con reglas, límites, arquitectura y flujo de trabajo
- [x] `CLAUDE.md` → apunta a `AGENTS.md`

**Aceptación:** `cargo xtask ci` en verde en local y en las tres plataformas de CI.

---

## Etapa 1: Overlay + ocultación de pantalla (por plataforma)

### Común (UI)
- [ ] Instalar dependencias de GTK4 (ver README → "Instalación por plataforma")
- [ ] `cargo run -p cluer` abre el overlay sin bordes y con fondo translúcido
- [x] Panel de diagnóstico que muestra qué funciones de ocultación están soportadas o fallan
- [ ] Arrastrar la ventana (gesto `GtkGestureDrag` sobre el panel)
- [ ] Mover con teclado (⌘/Ctrl + ⇧ + flechas): llega con los atajos globales (etapa 6)

### 🍎 macOS (`cluer-cloak/src/macos.rs`)
- [x] Implementación con `objc2-app-kit` (compila)
- [ ] Verificar que se oculta en: `screencapture`, QuickTime, Zoom, Google Meet (Chrome), Teams
- [ ] Verificar always-on-top sobre una app a pantalla completa
- [ ] Verificar que no aparece en el Dock ni en ⌘Tab
- [ ] Verificar el click-through (botón "Probar click-through")
- [ ] Documentar el resultado por versión de macOS (14 / 15 / 26) en `docs/pruebas-cloak.md`

### 🪟 Windows (`cluer-cloak/src/windows.rs`)
- [x] Implementación escrita (sin compilar todavía)
- [ ] Compilar en Windows (MSYS2 / gvsbuild para GTK4) y corregir la API de `windows`/`gdk4-win32`
- [ ] Verificar la exclusión en: Recortes, OBS, Teams, Zoom, Meet
- [ ] Verificar `HWND_TOPMOST`, que no aparece en la barra de tareas, y el click-through
- [ ] Desactivar animaciones con `DwmSetWindowAttribute(DWMWA_TRANSITIONS_FORCEDISABLED)`

### 🐧X Linux X11 (`cluer-cloak/src/linux/x11.rs`)
- [x] Implementación escrita con `x11rb` (EWMH + SHAPE), sin compilar todavía
- [ ] Compilar y probar en GNOME-X11 / KDE-X11 / i3
- [ ] Mensaje en la UI: "En X11 el overlay SÍ aparece en las capturas"

### 🐧W Linux Wayland (`cluer-cloak/src/linux/wayland.rs`)
- [x] Capacidades declaradas (todo parcial o no soportado)
- [ ] Feature `layer-shell` en `cluer-ui` con `gtk4-layer-shell` (overlay en KDE, Sway, Hyprland)
- [ ] Click-through mediante región de input vacía en la `gdk::Surface`
- [ ] Mensaje en la UI: "En Wayland el overlay SÍ aparece en las capturas"

**Aceptación:** en 🍎 y 🪟 el overlay es visible en pantalla y **no** aparece al compartir pantalla en Meet/Zoom. En 🐧 la UI informa claramente de la limitación.

---

## Etapa 2: Captura de audio (mic = "Yo", sistema = "Ellos")

### Común
- [x] Fuente genérica `PcmProcessSource` (proceso externo → PCM s16le mono)
- [x] Medidor de nivel en la UI (barras "Yo" / "Ellos")
- [x] Sesión degradada si falla una de las dos fuentes
- [ ] Migrar el micrófono a `cpal` (sin procesos externos) + remuestreo a 16 kHz con `rubato`
- [ ] VAD (Silero vía crate `voice_activity_detector` / `ort`) para recortar silencios
- [ ] Selector de dispositivo de entrada en ajustes

### 🍎 macOS (`cluer-audio/src/macos.rs`)
- [x] Sistema: `audiotee` como sidecar (`$CLUER_AUDIOTEE`, junto al ejecutable o en el PATH)
- [x] Micrófono: `sox -d` como sidecar (temporal)
- [ ] Compilar `audiotee` desde su repo (verificar licencia) y empaquetarlo en `Cluer.app/Contents/MacOS`
- [ ] Verificar el formato de salida de `audiotee` (¿s16le mono al pasar `--sample-rate`?)
- [ ] Probar el permiso "Grabación de audio del sistema" (macOS 14.2+)

### 🪟 Windows (`cluer-audio/src/windows.rs`)
- [ ] Sistema: WASAPI loopback (`wasapi` crate)
- [ ] Micrófono: `cpal`

### 🐧 Linux (`cluer-audio/src/linux.rs`)
- [x] Sistema: `parec --device=@DEFAULT_MONITOR@`
- [x] Micrófono: `parec --device=@DEFAULT_SOURCE@`
- [ ] Probar en PulseAudio y en PipeWire (pipewire-pulse)
- [ ] Alternativa nativa con el crate `pipewire` (opcional)

**Aceptación:** al iniciar la sesión, la barra "Yo" se mueve al hablar y la barra "Ellos" al reproducir un vídeo de YouTube.

---

## Etapa 3: Captura de pantalla
- [x] 🍎 v0: `screencapture -x` (botón "Preguntar" informa tamaño y backend)
- [ ] 🍎 Capturar la pantalla bajo el cursor (no sólo la principal)
- [ ] 🍎 v1: ScreenCaptureKit (`SCScreenshotManager`; comparte base con L1) con `objc2-screen-capture-kit`
- [ ] 🪟 Windows.Graphics.Capture o crate `xcap`
- [ ] 🐧X `xcap`
- [ ] 🐧W Portal `Screenshot` con `ashpd` (ocultar el overlay antes de capturar)
- [ ] Común: redimensionar (lado largo ≤ 1568 px) y pasar a JPEG q80 (`image` crate)
- [ ] Onboarding de permisos (🍎 Grabación de pantalla → abrir Ajustes del Sistema)

**Aceptación:** "Preguntar" genera una captura **en la que no aparece el overlay** (🍎/🪟).

---

## Etapa 4: Transcripción en vivo
- [x] Puertos `SttProvider` (factory) + `SpeechToText` (strategy) + registro `cluer_stt::providers()`
- [x] API keys cifradas en el llavero del SO (`cluer-secrets`) y `SttCatalog` (guardar/borrar/crear proveedor)
- [x] `cluer-stt::soniox`: WebSocket `stt-rt-v6`, key en cabecera, parciales/finales por `<end>`, keepalive, errores traducidos
- [x] `start_transcription`: `Receiver<AudioFrame>` → sesión STT → stream de `TranscriptEvent`
- [x] `cluer-cli stt …`: guardar la clave y probar en tiempo real con micrófono o WAV
- [x] Prueba real con clave de Soniox (`cluer-cli stt probar`) en español: funciona (2026-12-23)
- [ ] Runtime `tokio` en el composition root y puente con GTK (`relm4` commands / `sender.oneshot_command`)
- [ ] Pantalla de ajustes: elegir proveedor, idiomas y guardar la clave (usa `SttCatalog`)
- [ ] `cluer-stt::deepgram` (siguiente proveedor en la nube)
- [ ] `cluer-stt::local`: modelo local (Parakeet v3 con sherpa-onnx, o whisper.cpp)
- [ ] Conectar `take_frame_receivers()` → `start_transcription` → `Transcript` en la sesión
- [ ] Panel de transcripción en vivo en la UI (Yo / Ellos, los parciales en gris)
- [ ] Reconexión automática y backpressure (descartar audio si el STT va lento)

**Aceptación:** en una llamada real se ve la transcripción de ambos lados con < 1 s de retraso.

---

## Etapa 5: LLM, "Ask" y modos
- [ ] `cluer-llm::anthropic`: Messages API con `stream: true`, imágenes base64, parser SSE
- [ ] API key desde el llavero del SO (`keyring` crate); nunca dentro del binario
- [ ] Botón y atajo "Preguntar" → `AskAssistant::execute` → respuesta en streaming (markdown)
- [ ] Sugerencia automática: final de "Ellos" + `looks_like_question` + `mode.auto_suggest`
- [ ] Selector de modo (ya existe el desplegable) y editor de modos (prompt + documentos)
- [ ] Acciones rápidas: "¿Qué digo?", "Preguntas de seguimiento", "Resumen"

**Aceptación:** primer token en < 1,5 s; la respuesta tiene en cuenta la pantalla y la conversación.

---

## Etapa 6: Sesiones, persistencia y atajos globales
- [ ] `cluer-storage::sqlite` (`rusqlite`) en `dirs::data_dir()/cluer`
- [ ] Resumen y acciones al terminar la sesión (llamada al LLM)
- [ ] Historial de sesiones en la UI
- [ ] Atajos globales con el crate `global-hotkey` (🍎 / 🪟 / 🐧X; 🐧W vía portal `GlobalShortcuts`)
  - [ ] Mostrar/ocultar overlay · Preguntar · Mover ventana · Alternar click-through · Iniciar/detener sesión

**Aceptación:** se puede usar toda la app sin ratón y las sesiones sobreviven a un reinicio.

---

## Etapa 7: Empaquetado e instalación por plataforma
### 🍎 macOS
- [ ] Bundle `.app` (cargo-bundle o script) con GTK embebido (`gtk-mac-bundler` / dylibbundler)
- [ ] Info.plist: `NSMicrophoneUsageDescription`, `NSAudioCaptureUsageDescription`, `LSUIElement`
- [ ] Hardened runtime + entitlement `com.apple.security.device.audio-input`
- [ ] Firma Developer ID + notarización + `.dmg`
### 🪟 Windows
- [ ] Instalador MSI/MSIX (`cargo-wix` o Inno Setup) con DLLs de GTK4
- [ ] Firma de código
### 🐧 Linux
- [ ] Flatpak (runtime GNOME, permisos `--socket=pulseaudio`, portal de captura) y/o AppImage
- [ ] Paquetes `.deb`/`.rpm` con dependencias (`libgtk-4-1`, `pulseaudio-utils`)
### Común
- [ ] Auto-update (crate `self_update` o el updater de cada tienda)
- [ ] Aviso legal en el onboarding (consentimiento de grabación)

---

# Pista Live: agente audiovisual continuo (EN PAUSA)

> Aparcada el 2026-12-23: el modelo de visión necesario (~22 GB) no cabe en equipos normales. No se trabaja en L0–L4 hasta nueva decisión.

Abierto y local primero. Diseño, mediciones y reglas: [`LIVE.md`](LIVE.md). Va en paralelo a las etapas 1–7, que no cambian de número.


## L0: Prueba de viabilidad (antes de construir nada)
- [x] Elegir candidatos abiertos con licencia que permita uso comercial
- [x] Medir visión local: acierto y latencia (`spikes/l0-vision`)
- [ ] Repetir con capturas reales, elegidas por la persona y sin datos privados
- [ ] Accesibilidad de 🍎: ¿qué apps exponen sus controles y cuánto tarda leerlos?
- [ ] Voz en español: latencia de Voxtral Realtime y Qwen3-TTS
- [ ] Todo a la vez: memoria, latencia y temperatura durante 15 minutos
- [ ] 10 tareas de varios pasos **proponiendo** acciones, sin ejecutarlas

**Aceptación:** tabla de `LIVE.md` §7 completa y decisión escrita. Si alguna pieza abierta no llega, se decide ahí si se cambia por una comercial.

## L1: Pantalla continua
- [ ] Puerto `ScreenStream` en `cluer-domain` (fotograma con número y hora)
- [ ] `FrameGate`: detecta cambio y espera a que la pantalla se estabilice, con tests
- [ ] `LiveContext` que solo crece por el final, con colas acotadas y tests
- [ ] 🍎 `SCStream` (ScreenCaptureKit)
- [ ] Puerto `VisualAgent` y crate `cluer-operator`: precarga de fotogramas en llama.cpp
- [ ] Apps excluidas de la captura
- [ ] 🪟 Windows.Graphics.Capture · 🐧X XShm + XDamage · 🐧W portal ScreenCast + PipeWire

**Aceptación:** 10 minutos sin que crezca la memoria; con la pantalla quieta no se envía nada; al preguntar, el fotograma ya está cargado.

## L2: Voz continua
- [ ] `cluer-stt`: Voxtral Realtime local (sirve también para la etapa 4)
- [ ] Puerto `SpeechOutput` y crate `cluer-tts`
- [ ] Callar al instante cuando la persona habla
- [ ] Versión por encargo, para descartar los obsoletos

**Aceptación:** conversación en español sin conexión a internet, y se puede interrumpir.

## L3: Control del ordenador, con seguridad incluida
- [ ] Puertos `InputController` y `UserActivity`, y crate `cluer-input`
- [ ] `ActionPolicy`: permitir / confirmar / bloquear, con tests; el ejecutor solo acepta acciones autorizadas
- [ ] Prioridad humana y parada (doble Escape, atajo, botón)
- [ ] Indicador visible y registro de acciones
- [ ] 🍎 `CGEvent` + permiso de Accesibilidad
- [ ] `VisualAgent` pide y verifica acciones, en bucle **secuencial**
- [ ] 🪟 `SendInput` · 🐧X XTEST · 🐧W portal RemoteDesktop

**Aceptación:** completa una tarea sencilla; mover el ratón lo pausa; no envía ni borra nada sin confirmación.

## L4: Todo en paralelo
- [ ] `LiveEngine`: percepción, razonamiento, acción y voz simultáneos
- [ ] Descartar acciones basadas en un fotograma obsoleto
- [ ] Empezar pasos reversibles mientras la persona habla
- [ ] Compactar el contexto y renovar la sesión sin cortes
- [ ] Límite de duración
- [ ] Repetir las 10 tareas de L0 y comparar con el bucle secuencial de L3

**Aceptación:** es claramente más rápido que L3 en las mismas tareas, sin perder acierto.
