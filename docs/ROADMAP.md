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
- [x] Instalar dependencias de GTK4 (ver README → "Instalación por plataforma"); macOS: GTK 4.24
- [x] `cargo run -p cluer` abre el overlay sin bordes y con fondo translúcido (macOS)
- [x] Panel de diagnóstico que muestra qué funciones de ocultación están soportadas o fallan
- [x] Botón "Invisible / Visible": activa o quita la ocultación en capturas en tiempo real
- [ ] Arrastrar la ventana desde las zonas libres de la barra (`GtkWindowHandle`; falta verificarlo en el Mac)
- [ ] Mover con teclado (⌘/Ctrl + ⇧ + flechas): llega con los atajos globales (etapa 6)

### 🍎 macOS (`cluer-cloak/src/macos.rs`)
- [x] Implementación con `objc2-app-kit` (compila)
- [x] Verificar que se oculta en `screencapture` (macOS 27: `sharingState = none`, capa 1000)
- [ ] Verificar que se oculta en: QuickTime, Zoom, Google Meet (Chrome), Teams
- [ ] Verificar always-on-top sobre una app a pantalla completa
- [ ] Verificar que no aparece en el Dock ni en ⌘Tab
- [x] Verificar el click-through (botón "Probar click-through")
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
- [x] macOS: micrófono y audio del sistema nativos con `cpal` 0.18 + `framer.rs` (mono, remuestreo a 16 kHz, bloques de 100 ms)
- [ ] VAD (Silero vía crate `voice_activity_detector` / `ort`) para recortar silencios
- [ ] Selector de dispositivo de entrada en ajustes

### 🍎 macOS (`cluer-audio/src/macos.rs`)
- [x] Sistema: `cpal` loopback (Core Audio Process Taps, macOS 14.6+). Sustituye a `audiotee`
- [x] Micrófono: `cpal` (Core Audio). Sustituye a `sox`
- [x] Probar en la app: barras "Yo" y "Ellos" con los permisos de micrófono y de grabación de audio del sistema
- [ ] `Info.plist` del bundle con `NSMicrophoneUsageDescription` y `NSAudioCaptureUsageDescription` (etapa 7)

### 🪟 Windows (`cluer-audio/src/windows.rs`)
- [x] Sistema: `cpal` loopback sobre el dispositivo de salida (WASAPI, `AUDCLNT_STREAMFLAGS_LOOPBACK`), reutilizando `framer.rs`
- [x] Micrófono: `cpal` (WASAPI), con aviso que lleva a Configuración → Privacidad y seguridad → Micrófono
- [ ] ⚠️ **PROBAR EN 🪟**: sesión con Soniox o un modelo local; «Yo» = micrófono, «Ellos» = lo que suena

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
- [x] 🪟 v0: GDI `BitBlt` del monitor bajo el cursor (o el pedido por índice) → BGRA → JPEG ≤ 1600 px q75
      (`cluer-screen/src/windows.rs` + `encode.rs`, con tests). GDI respeta `WDA_EXCLUDEFROMCAPTURE`.
      ⚠️ **PROBAR EN 🪟**: que la captura llegue al asistente y que el overlay no salga en ella
- [ ] 🪟 v1: `Windows.Graphics.Capture` (más rápido, HDR)
- [ ] 🐧X `xcap`
- [ ] 🐧W Portal `Screenshot` con `ashpd` (ocultar el overlay antes de capturar)
- [ ] Común: redimensionar (lado largo ≤ 1568 px) y pasar a JPEG q80 (`image` crate)
- [ ] Onboarding de permisos (🍎 Grabación de pantalla → abrir Ajustes del Sistema)
- [x] El aviso «sin captura» depende del sistema (`ask::capture_warning`): solo en 🍎 manda a Grabación de pantalla;
      si el sistema aún no tiene captura, lo dice en vez de mandar a unos ajustes que no existen

**Aceptación:** "Preguntar" genera una captura **en la que no aparece el overlay** (🍎/🪟).

---

## Etapa 4: Transcripción en vivo
- [x] Puertos `SttProvider` (factory) + `SpeechToText` (strategy) + registro `cluer_stt::providers()`
- [x] API keys cifradas en el llavero del SO (`cluer-secrets`) y `SttCatalog` (guardar/borrar/crear proveedor)
- [x] `cluer-stt::soniox`: WebSocket `stt-rt-v6`, key en cabecera, parciales/finales por `<end>`, keepalive, errores traducidos
- [x] `start_transcription`: `Receiver<AudioFrame>` → sesión STT → stream de `TranscriptEvent`
- [x] `cluer-cli stt …`: guardar la clave y probar en tiempo real con micrófono o WAV
- [x] Prueba real con clave de Soniox (`cluer-cli stt probar`) en español: funciona (2026-12-23)
- [x] Runtime `tokio`: el de `relm4` (`relm4::spawn`); los eventos vuelven a la UI con `sender.input`
- [ ] Pantalla de ajustes: elegir proveedor, idiomas y guardar la clave (usa `SttCatalog`)
- [ ] `cluer-stt::deepgram` (siguiente proveedor en la nube)
- [x] `cluer-stt::local`: Parakeet v3 (onnx-asr int8) con `parakeet-rs`; detector de voz + parciales cada 1 s +
      final tras 0,7 s de pausa; un modelo en memoria para los dos canales. Probado con la CLI (`--wav`) 2026-12-29
- [x] Ajustes → «Modelos en este equipo»: Descargar (con avance) / Usar / Eliminar. Puerto `LocalModelStore`;
      `cluer-stt::local::download` baja de Hugging Face con revisión fija (+ anteriores de respaldo), tamaño y
      SHA-256 por archivo (`.part` → nombre final solo si el hash cuadra), o copia de Handy si ya lo tiene.
      Cluer usa solo su carpeta (`<datos>/cluer/models`); nunca toca la de otras apps
- [ ] ⚠️ Probar la descarga desde Ajustes en 🍎 (copia desde Handy) y en un equipo sin el modelo (Hugging Face)
- [ ] ⚠️ Prueba real en una sesión (micrófono + audio del sistema) con el modelo local
- [x] Más modelos locales: Canary 180M Flash (`local/canary.rs`) y Whisper Small/Turbo q4 (`local/whisper.rs`,
      `mel.rs`, `whisper_tokens.rs`) sobre ONNX Runtime en la CPU; parciales por modelo
- [ ] ⚠️ Probar Canary y Whisper en una sesión real (micro + audio del sistema)
- [x] Conectar `take_frame_receivers()` → `metered` (medidor) → `start_transcription` → `LiveTranscript`
- [x] Panel de transcripción en vivo en la UI (Yo / Ellos, los parciales en gris)
- [x] Filtro de eco: lo que el micrófono oye de los altavoces no se transcribe como "Yo" (`echo.rs`)
- [x] Fin de frase a 1 s de silencio (`max_endpoint_delay_ms`; antes 2 s)
- [ ] Verificar en una llamada real: ambos lados con < 1 s de retraso
- [ ] Cancelación de eco acústica real (Voice Processing de macOS / WebRTC AEC) si el filtro por texto no basta
- [ ] Reconexión automática y backpressure (descartar audio si el STT va lento)

**Aceptación:** en una llamada real se ve la transcripción de ambos lados con < 1 s de retraso.

---

## Etapa 5: LLM, "Ask" y modos
- [x] Puertos `LlmProvider` (factory) + `LlmClient` (strategy); catálogo común `ProviderCatalog` para STT y LLM
- [x] `cluer-llm::compat`: protocolo de chat compatible con streaming (SSE) e imágenes en base64, probado contra servidor falso
- [x] Proveedores: DeepSeek (`deepseek-flash`, predeterminado), Gemini (`gemini-3.5-flash-lite`), OpenRouter (`openrouter/auto`)
- [x] Proveedor OpenAI (protocolo compatible, `gpt-5-mini`): `max_completion_tokens`, razonamiento mínimo y lista
      de modelos solo de chat. Sin saldo por API (se ve en su web)
- [x] Proveedor Anthropic / Claude (`cluer-llm::anthropic`, Messages API propia, `claude-opus-5-5`): esfuerzo
      bajo + `fallbacks` del servidor en los modelos que lo admiten; si el modelo lo rechaza (400) se repite sin ello
- [x] Proveedor Ollama (local, sin API key, `OLLAMA_HOST` o `127.0.0.1:11434`): lista los modelos instalados
      con `/api/tags` (sin embeddings, indica si ven la pantalla o razonan). Si el modelo no ve imágenes, se repite
      sin la captura y se avisa en la respuesta. Si Ollama está cerrado, el error lo dice
- [ ] ⚠️ Prueba real con OpenAI y con Anthropic (clave propia en Ajustes) y medición al primer token
- [x] Modo rápido por proveedor (razonamiento apagado o mínimo); si el modelo lo rechaza (400) se repite sin él
- [x] API keys en el llavero del SO (`llm.<proveedor>.api_key`); `cluer-cli llm guardar-clave|preguntar`
- [x] Botón "Preguntar" → captura + transcripción + modo → respuesta en streaming en el panel
- [x] Prueba real con DeepSeek (`deepseek-flash`): lee bien la pantalla (2026-12-23)
- [x] Prueba real con Gemini y medición al primer token (2026-12-23, con modo rápido, captura 1600 px):
      DeepSeek `deepseek-flash` 1,9 s · Gemini `gemini-3.5-flash-lite` 3,1 s · `gemini-3.6-flash` 8,3 s
- [x] Reducir la captura antes de enviarla: 1600 px JPEG con `sips` (1,8 MB → ~210 KB, 0,27 s en total)
- [x] Rediseño en una sola tarjeta (2026-12-23), revisado en el Mac: arriba el campo
      "Pregunta lo que sea…" + ↵; en medio el chat (burbuja de la pregunta, respuesta en markdown,
      código con números de línea y botón copiar) o la transcripción; abajo el menú con "Preguntar ⌘↵",
      íconos SVG propios (captura sí/no, indetectable/visible con contorno punteado, modos, sesión),
      "Transcripción ↓ / Respuesta ↑" y "Nuevo chat ⌘R"
- [x] Historial del chat: se reenvían las 3 últimas preguntas con su respuesta (solo texto)
- [x] Click-through desde el menú, con atajo global ⌘⇧Espacio para volver (ver etapa 6)
- [x] Pregunta escrita por la persona (campo de texto); ⌘↵ / Ctrl+↵ pregunta dentro de la ventana
- [x] Respuesta con formato markdown (negrita, cursiva, código, títulos, viñetas)
- [x] Sugerencia automática: frase final de "Ellos" que parece pregunta, en modos con `auto_suggest`
      (Reunión, Ventas), sin respuesta en curso y con 10 s de pausa entre sugerencias
- [x] Selector de modo en el menú ▦
- [x] Acciones rápidas en el menú ▦: "¿Qué digo?", "Preguntas de seguimiento", "Resumen"
- [ ] Probar en el Mac: historial ("¿y en Python?"), acciones rápidas y sugerencia automática en modo Reunión

Pasan a otras etapas: el editor de modos (prompt + documentos) y el atajo global para "Preguntar"
van a la etapa 6 (ajustes y atajos).

### Mejoras opcionales (sin etapa fija)
- [ ] Bajar el primer token a < 1,5 s: captura más pequeña (1280 px / recorte de la ventana activa) o imagen solo cuando haga falta
- [x] "Ver captura": guardar la imagen enviada en cada turno y poder abrirla (hecho en la etapa 6)
- [ ] Búsqueda en internet: la API de DeepSeek no busca en la web. Opciones: modelos `:online` de OpenRouter
      (lo más rápido), Google Search de Gemini (API nativa) o una herramienta propia (Brave/Tavily, otra clave)
- [ ] Resaltado de sintaxis en los bloques de código
- [ ] Anthropic (Claude) como proveedor con protocolo propio

**Aceptación:** la respuesta tiene en cuenta la pantalla y la conversación, y sigue el hilo del chat.
Primer token medido: ~1,9 s con DeepSeek (el objetivo de < 1,5 s queda como mejora opcional).

---

## Etapa 6: Sesiones, persistencia, atajos globales, ajustes y permisos
- [x] `cluer-storage::SqliteSessionStore` (`rusqlite` con SQLite embebido) en `dirs::data_dir()/cluer/sessions.db`:
      transcripción, preguntas/respuestas y resumen; esquema versionado (`user_version`). Al detener una sesión
      con conversación se guarda sola
- [x] Resumen y acciones al terminar la sesión (llamada al LLM): se escribe en el chat (📝) y se guarda con la
      sesión; si la sesión es muy larga se manda el final (60 000 caracteres)
- [x] Historial de sesiones en la UI (▦ → Historial…): lista con fecha, duración, modo y vista previa; detalle
      con resumen, preguntas y transcripción; borrar con confirmación. En el detalle, segunda barra propia (← Atrás · Resumen · Transcripción ·
      Preguntas · Reanudar · Borrar): solo se dibuja la pestaña elegida. **Reanudar** carga el chat, vuelve a
      escuchar y al detener suma lo nuevo a la misma sesión y rehace el resumen. Falta probarlo en el Mac
- [x] Atajos globales: puerto `GlobalHotkeys` + crate `cluer-hotkeys` con `global-hotkey` (🍎 / 🪟 / 🐧X)
  - [x] Alternar click-through con ⌘⇧Espacio / Ctrl+Shift+Espacio (sin botón en la barra: solo con el atajo; la tarjeta se vuelve más transparente mientras está activo)
  - [x] 🐧 Wayland vía portal `GlobalShortcuts` (`cluer-hotkeys/src/wayland.rs`, crate `ashpd`): hilo propio con
        runtime de tokio; las teclas se traducen al formato XDG (`CTRL+SHIFT+backslash`, `portal_keys.rs`, con tests)
        y el escritorio decide (diálogo la primera vez). Mientras se edita un atajo no se rehace la sesión, solo se
        ignoran las pulsaciones. Con `GDK_BACKEND=x11` se usa `global-hotkey` (X11).
        ⚠️ **PROBAR EN 🐧 WAYLAND** (GNOME 48+ / KDE): solo compilado desde el Mac (`cargo clippy --target aarch64-unknown-linux-gnu`)
  - [x] Al estilo de Cluely: mostrar/ocultar ⌘\ · Preguntar ⌘↵ · Iniciar/detener sesión ⌘⇧\ · mover la ventana
        ⌘ + flechas (40 pt, sin salir de la pantalla; 🍎 `setFrameOrigin`, 🪟 `SetWindowPos`, 🐧X `ConfigureWindow`).
        En Windows/Linux, Ctrl. Cada atajo se registra por separado: si otra app usa uno, los demás siguen y se avisa.
        Los tooltips muestran el atajo. Falta probarlo en el Mac (🪟/🐧 solo compilados con `cargo check`)
  - [x] Atajos configurables (▦ → Atajos de teclado…): una fila por acción con sus teclas; clic = «Pulsa las
        teclas…», Esc cancela, Borrar lo quita, flecha circular = volver al de fábrica. Avisa si choca con otra
        acción o si otra app ya lo usa. Se guardan solo los cambiados en `config.toml` (`[shortcuts]`).
        Nuevas acciones: chat nuevo ⌘E, ajustes ⌘, y subir/bajar en la respuesta ⇧⌘↑/↓. Falta probarlo en el Mac

### Ajustes y permisos (primer arranque)
Contexto: macOS pregunta cada permiso **una sola vez**; si no se responde o se rechaza, no vuelve a
preguntar y hay que activarlo en Ajustes. El permiso queda a nombre de la app que lo pide (en
desarrollo, la terminal; empaquetado, `Cluer.app`).
- [x] Puerto `PermissionChecker` en el dominio + crate `cluer-permissions` con un archivo por SO; textos y
      reglas en `cluer-application::use_cases::permissions` (2026-12-23)
  - Estado de cada permiso: concedido / denegado / sin preguntar / no aplica en este SO
  - 🍎 Micrófono (`AVCaptureDevice`), Grabación de pantalla (`CGPreflightScreenCaptureAccess` /
    `CGRequestScreenCaptureAccess`), audio del sistema sin consulta pública (se pide al abrir el tap).
    Accesibilidad no hace falta: los atajos usan `RegisterEventHotKey`
  - 🪟 Micrófono leído del registro (`ConsentStore\microphone`), sin probar en Windows · 🐧 nada que pedir
- [x] Página "Permisos" (▦ → Permisos…, y sola al arrancar si falta alguno): estado, "Pedir" y
      "Abrir Ajustes"; se relee al volver a la ventana. Probada en el Mac (2026-12-23)
- [x] Volver a comprobar los permisos al iniciar una sesión o al pulsar "Preguntar", con un aviso claro si falta alguno
- [x] Página "Ajustes" (▦ → Ajustes…): proveedor y modelo del asistente, proveedor e idiomas de la
      transcripción, API keys (guardar/borrar en el llavero, sin mostrarlas)
- [x] Editor de modos (▦ → Editar modos…): nombre, instrucciones, documentos de contexto (texto pegado, máx.
      60 000 caracteres cada uno), captura (nunca / al preguntar / siempre) y sugerencia automática. Se guardan en
      `dirs::config_dir()/cluer/modes.toml` (`TomlModeStore`); los de fábrica se pueden editar y restablecer, los
      propios borrar (con confirmación). Falta probarlo en el Mac
  - [x] Cargar documentos de contexto desde archivo: «Cargar archivo…» abre el selector del sistema; .txt/.md en
        UTF-8, nombre = el del archivo (`modes::doc_from_file`, con tests). PDF/DOCX más adelante. Falta probarlo en el Mac
- [x] Cambiar proveedor y modelo del asistente **en tiempo de ejecución** desde Ajustes: la siguiente
      pregunta ya usa el nuevo; la transcripción cambia en la próxima sesión
- [x] Configuración (no secretos) en `dirs::config_dir()/cluer/config.toml` con puerto `ConfigStore` y
      `cluer-storage::TomlConfigStore`; también recuerda el último modo. Los secretos siguen en el llavero
- [x] Varios modelos por proveedor y familia en Ajustes: lista guardada (`[[assistant.saved]]` / `[[transcription.saved]]`),
      «+ Añadir modelo» con API key y **modelos buscados en la web** (DeepSeek/OpenRouter `/models`, Gemini API
      propia, Soniox solo tiempo real), elegir el predeterminado y **saldo/consumo** (DeepSeek saldo, OpenRouter
      gasto y límite de la clave, Soniox gastado este mes; Gemini no lo publica). Falta probarlo en el Mac.
- [x] Introducción de la primera vez, en una **ventana propia** «Bienvenida a
      Cluer» (normal, sin las barras del overlay; el overlay se esconde hasta terminar; cerrarla = «Saltar»), 5 pasos: qué es Cluer,
      **tus datos** (a quién llega cada dato con la configuración actual y dónde se guarda: historial, capturas,
      ajustes, modelos y API keys en el llavero), permisos, asistente (nube / Ollama) y transcripción (Soniox /
      modelos locales), con «Configurar» que abre Ajustes en la misma ventana y «← Volver a la introducción». «Saltar» nunca pasa de
      largo «Tus datos». Se recuerda en `config.toml` (`[welcome] done`) y se puede volver a ver desde Ajustes.
      Lógica y textos en `cluer-application::use_cases::onboarding` (con tests). ⚠️ Falta probarla en el Mac
- [x] La CLI avisa si falta un permiso y cómo darlo: `cluer-cli permisos` (estado, por qué y dónde darlo) y aviso previo en `stt probar` (micrófono) y `llm preguntar` (pantalla)

- [x] Capturas en el historial: la captura que se manda al preguntar se guarda en WebP (calidad 80) en
      `dirs::data_dir()/cluer/captures/<sesión>/`; la base solo guarda el nombre (esquema v2). Miniatura bajo
      la pregunta en el chat y en Historial → Preguntas; doble clic = visor grande. Nunca se reenvían al
      asistente (test en `ask.rs`). Al reanudar vuelven al chat. Interruptor en Ajustes; al borrar la sesión
      se borra su carpeta. Falta probarlo en el Mac
- [x] El overlay no se maximiza con doble clic (antes tapaba la pantalla y se comía los clics)
- [x] 🍎 La parte transparente de la ventana deja pasar los clics: se mira el puntero cada 60 ms y fuera de la
      tarjeta se activa `ignoresMouseEvents` (regla en `cluer-application::overlay`).
  - [x] 🪟 Igual con `GetCursorPos` + `ScreenToClient`, dividido por la escala (`GetDpiForWindow` / 96). El
        click-through ya no quita `WS_EX_LAYERED` (una ventana layered sin atributos no se dibuja): se pone una vez
        con opacidad 255 y solo se cambia `WS_EX_TRANSPARENT`.
        ⚠️ **PROBAR EN 🪟**: que la ventana se siga viendo y que la escala coincida al 125 % / 150 %
  - [x] 🐧 X11 y Wayland: sin mirar el puntero, la región de entrada de la superficie GDK es la tarjeta
        (`InputShape` en `overlay.rs`, con tests); click-through a mano = región vacía. También en Wayland.
        ⚠️ **PROBAR EN 🐧 X11 y WAYLAND**

### Overlay: plegar y desplegar
- [x] Con el chat plegado (botón ←), poder desplegarlo sin preguntar: el ← pasa a ↓ "Desplegar" (regla en `overlay::panel_state`)
- [x] Desplegar el chat al hacer clic en el campo de texto

### Al final de la etapa
- [x] 🍎 Cluer ya no desaparece cuando otra app pasa a pantalla completa (probado en macOS 27, 2026-12-26).
      En macOS 26+ solo los paneles no activantes entran en el Space de pantalla completa de otra app. La
      ventana de GTK está envuelta por KVO (no se puede cambiar su clase a `NSPanel`), así que se añade
      `_isNonactivatingPanel` a `GdkMacosWindow` respondiendo sí solo para el overlay, más
      `_setPreventsActivation:` y `_setWindowTag` (`cluer-cloak/src/macos/panel.rs`). Accesorio desde el
      arranque y un vigilante cada 500 ms que reaplica nivel/Spaces y lo anota. `CLUER_NO_PANEL=1` lo desactiva.
  - [x] 🪟 El vigilante vuelve a poner `HWND_TOPMOST` si se perdió, y si la ventana de primer plano tapa su monitor
        entero (pantalla completa sin bordes) sube el overlay sin quitarle el foco (`Area::covers`).
        Los juegos en pantalla completa **exclusiva** no dejan ver ninguna ventana encima.
        ⚠️ **PROBAR EN 🪟**
  - [x] 🐧 X11: vuelve a pedir `_NET_WM_STATE_ABOVE` si se perdió y, si la ventana activa tiene
        `_NET_WM_STATE_FULLSCREEN`, reordena el overlay encima. Depende del gestor de ventanas.
        ⚠️ **PROBAR EN 🐧 X11**
  - [ ] ⏳ **PENDIENTE (hacer cuando se pruebe en 🐧 Linux):** en Wayland Cluer no puede ponerse por encima de las
        demás ventanas, porque Wayland no lo permite a las apps normales. La salida sería `gtk4-layer-shell`
        (protocolo `wlr-layer-shell`: KDE Plasma, Sway, Hyprland…), que **no funciona en GNOME**

**Aceptación:** se puede usar toda la app sin ratón, las sesiones sobreviven a un reinicio y en el
primer arranque la app pide (o explica cómo dar) todos los permisos que necesita.

---

## Etapa 7: Empaquetado e instalación por plataforma
### 🍎 macOS
- [x] Bundle `.app` con GTK embebido: `cargo xtask package` → `target/dist/Cluer.app` (`xtask/src/bundle_macos.rs`).
      Copia las 44 `.dylib` de Homebrew a `Contents/Frameworks` y reescribe sus rutas (`@executable_path/…`,
      como `dylibbundler`), más los esquemas de GTK y el lector SVG de gdk-pixbuf. Al arrancar desde el bundle,
      `apps/cluer/src/bundle.rs` fija `GSETTINGS_SCHEMA_DIR`, `GDK_PIXBUF_MODULE_FILE`… y escribe
      `loaders.cache` en `~/Library/Caches/app.cluer.Cluer`. Comprobado con `lsof`: no carga nada de Homebrew
      (solo lee las traducciones de GTK si existen). Icono: `packaging/macos/icon.svg` → `Cluer.icns`
- [x] Info.plist: `NSMicrophoneUsageDescription`, `NSAudioCaptureUsageDescription`, `LSUIElement`, id `app.cluer.Cluer`
- [x] Hardened runtime + entitlements (`packaging/macos/entitlements.plist`): `device.audio-input` y
      `cs.disable-library-validation` (necesario con firma local; quitar con Developer ID)
- [x] `.dmg` con acceso directo a Aplicaciones (`target/dist/cluer-<versión>-macos-arm64.dmg`) y firma local (ad-hoc).
      En otro Mac: Ajustes del Sistema → Privacidad y seguridad → «Abrir igualmente» la primera vez. Falta probar
      la instalación desde el `.dmg`
- [x] `LSMinimumSystemVersion` real: lo lee de las librerías del bundle (`otool -l`, `minos`). Antes decía 13.0 y
      las de Homebrew pedían la macOS de la máquina (27): no habría arrancado en Macs más antiguos
- [ ] ⏳ Firma Developer ID + notarización (cuando haya cuenta de Apple Developer, 99 USD/año)
- [ ] Traducciones de GTK dentro del bundle (`share/locale/es`), para los textos propios de GTK
### 🪟 Windows
- [x] Instalador Inno Setup (`packaging/windows/`: `build.ps1` + `cluer.iss`) con GTK 4 de gvsbuild (zip fijado con
      SHA-256), por usuario y sin administrador; sin consola (`windows_subsystem`). Inno y no MSI: GTK son miles de
      archivos y WiX pide declararlos uno a uno. ⚠️ **Sin probar**: se compila solo en el workflow de release
  - [x] Sin el crate `gdk4-win32`: su 0.9 enlaza `gdk_win32_display_get_win32hcursor`, que GTK 4.24 ya no exporta
        (fallo de enlace en el primer release). El HWND sale de `gdk_win32_surface_get_handle` por FFI
        (`cluer-ui/src/native_handle/windows.rs`)
- [ ] Firma de código
### 🐧 Linux
- [x] AppImage (`packaging/linux/build-appimage.sh`: linuxdeploy + plugin GTK, fijados con SHA-256), compilado en
      Ubuntu 24.04 (ONNX Runtime no enlaza con el libstdc++ de 22.04). Probado en Docker (aarch64): arranca y
      muestra la bienvenida en un 24.04 sin GTK instalado
- [ ] Flatpak (runtime GNOME, permisos `--socket=pulseaudio`, portal de captura)
- [ ] Paquetes `.deb`/`.rpm` con dependencias (`libgtk-4-1`, `pulseaudio-utils`)
### Común
- [x] Versión = fecha y hora UTC del release, tag `vcluer-AAAA-MM-DD-HH.MM.SS` (`xtask/src/version.rs`, con tests:
      de ahí salen `CFBundleVersion`, la versión de Windows y la que se ve en Ajustes). `cargo xtask tag` lo crea
- [x] Workflow de release (`.github/workflows/release.yml`): al subir un tag `vcluer-*`
      compila `.dmg`, AppImage e instalador de Windows y crea un release en borrador con `SHA256SUMS` y procedencia.
      ⚠️ Falta la primera ejecución real en GitHub
- [x] Sin certificados del sistema (`ca-certificates`) Cluer ya no se cae al arrancar: `reqwest::Client::new()`
      hacía panic; ahora la descarga de modelos da un error claro (lo encontró la prueba del AppImage)
- [x] Aviso de versión nueva: al abrir y cada 6 h, `cluer-updates` lee el último release **publicado** de GitHub
      (`/releases/latest`, nunca borradores); si es más nuevo, el pie del panel muestra «⬆ Actualizar a …», que abre
      la descarga del instalador de ese sistema (lógica y tests en `use_cases/updates.rs`). Contado en «Tus datos»
- [x] Instalación con un comando: `install.sh` (macOS y Linux, `curl … | sh`) e `install.ps1` (Windows, `irm … | iex`):
      último release publicado, SHA-256 contra `SHA256SUMS`, sin sudo ni avisos de app sin firmar. Probados contra
      un release falso: macOS (instala y la firma sigue válida), Ubuntu 24.04 x86_64 con `dash`, PowerShell
      (hasta lanzar el `.exe`; ⚠️ PROBAR EN 🪟 la instalación silenciosa de Inno)
- [ ] Actualizar sin pasar por el navegador (descargar, comprobar `SHA256SUMS` e instalar; requiere firmar)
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
