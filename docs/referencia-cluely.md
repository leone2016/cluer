# Cluely (New) v2.1.29: resumen técnico ejecutivo para replicarla

> **Fecha:** 2026-12-13
> **Fuente:** `/Applications/Cluely (New).app`, revisado de forma local.
> **Alcance:** este documento sirve para construir una app **propia** con funciones equivalentes. No incluye código, marca ni assets de Cluely.

### Cómo leer este documento
Cada dato lleva una de estas marcas según su origen:

- **[OBSERVADO]**: se comprobó directamente en el bundle (Info.plist, entitlements, binarios, módulos nativos desempaquetados).
- **[INFERIDO]**: se deduce de lo observado o del comportamiento público del producto. **El JS de la app (`app.asar`) no se extrajo**, así que la lógica interna (prompts, endpoints, nombres de modos) no está verificada.
- **[DISEÑO]**: es la propuesta de cómo implementarlo en el clon.

---

## 1. Resumen ejecutivo

Cluely es una **app Electron 40 para macOS** (también se compila para Windows). Funciona como un **overlay translúcido, siempre visible y excluido de la captura de pantalla**. Escucha a la vez el **micrófono** y el **audio del sistema**, transcribe en tiempo real, captura pantalla cuando se le pide y envía todo ese contexto a un LLM para dar respuestas o sugerencias.

Para replicarla hacen falta cinco piezas:

| # | Pieza | Cómo lo hace Cluely | Dificultad |
|---|---|---|---|
| 1 | Ventana overlay "undetectable" | API de Electron `setContentProtection(true)` (→ `NSWindow.sharingType = .none`), always-on-top, sin Dock y con animaciones desactivadas mediante un addon nativo | Baja |
| 2 | Captura de pantalla | `desktopCapturer` / ScreenCaptureKit, y la imagen va al LLM | Baja |
| 3 | Audio del sistema | Binario **`audiotee` 0.0.7** (Core Audio Process Taps, macOS 14.2+) que emite PCM por stdout | Media |
| 4 | Audio de micrófono y VAD | `getUserMedia` + **Silero VAD** (`@ricky0123/vad-web` + `onnxruntime-web`); `sox` como alternativa | Media |
| 5 | Transcripción en vivo y LLM | STT por streaming en la nube y LLM multimodal (proveedores no verificados) | Media/Alta |

**Estimación (1 desarrollador senior):** MVP funcional en 2–3 semanas. Paridad razonable en 6–8 semanas.

---

## 2. Datos del bundle [OBSERVADO]

| Campo | Valor |
|---|---|
| Bundle ID | `com.cluely.app.april22` |
| Versión | 2.1.29 |
| Runtime | **Electron 40.8.0** (Chromium + Node) |
| Arquitecturas | Universal (arm64 + x86_64) |
| macOS mínimo | 12.0 (el audio del sistema requiere 14.2+) |
| Deep link | `cluely-v2://` (usado para el login OAuth y el retorno desde el navegador) |
| Auto-update | `electron-updater`, proveedor S3 sobre **Cloudflare R2** (bucket `cluely-v2-desktop-glass-releases-prod`) |
| Categoría | `public.app-category.developer-tools` |
| ATS | `NSAllowsArbitraryLoads = true` y excepciones para `localhost`/`127.0.0.1` (servidor local o callback OAuth) |
| Datos de usuario | `~/Library/Application Support/{cluely, cluely-v2, cluely-v2-april22}` |
| `LSEnvironment` | `MallocNanoZone=0` (workaround habitual de Electron) |

### Entitlements (hardened runtime)
```
com.apple.security.cs.allow-jit                      = true
com.apple.security.cs.allow-unsigned-executable-memory = true   # V8 / WASM (onnxruntime)
com.apple.security.device.audio-input                = true     # micrófono
com.apple.security.device.camera                     = true
```
### Permisos TCC declarados (Info.plist)
`NSMicrophoneUsageDescription`, `NSAudioCaptureUsageDescription` (**obligatorio para Core Audio Taps**), `NSCameraUsageDescription`, `NSBluetooth*`.
El permiso de **Screen Recording** no se declara en el plist; macOS lo pide en tiempo de ejecución.

### Estructura de recursos
```
Resources/
├── app.asar                         (28.7 MB: main + preload + renderer, React casi seguro)
├── app.asar.unpacked/node_modules/
│   ├── electron-liquid-glass@1.1.1  → efecto "Liquid Glass" (NSGlassEffectView, macOS 26) con fallback a blur
│   └── electron-app-universal-protocol-client@2.1.1 → deep links cluely-v2://
└── extra-resources/
    ├── native/window-animations.node   → addon N-API: disableWindowAnimations()
    ├── audiotee-0.0.7/audiotee          → captura del audio del sistema (Swift, Core Audio taps)
    ├── sox-14.4.2-macosx/sox            → captura/conversión de audio (fallback y Windows)
    ├── sox-14.4.1-win32/sox.exe         → build de Windows
    └── vad/npm/
        ├── @ricky0123/vad-web@latest/dist/{bundle.min.js, silero_vad_legacy.onnx}
        └── onnxruntime-web/dist/{ort.js, ort-wasm-simd-threaded.jsep.wasm}
```

---

## 3. Arquitectura

```
┌──────────────────────────── MAIN PROCESS (Node) ─────────────────────────────┐
│ WindowManager ── overlay BrowserWindow(s): contentProtection, alwaysOnTop,   │
│                  skipTaskbar, visibleOnAllWorkspaces, dock.hide()            │
│ HotkeyManager ── globalShortcut (⌘↩ ask, ⌘\ toggle, ⌘⇧ arrows move…)         │
│ CaptureService ─ desktopCapturer / screencapture → PNG/JPEG base64           │
│ SystemAudio ──── spawn(audiotee --sample-rate 16000) → PCM s16le stdout      │
│ SessionManager ─ start/stop session, buffers, transcript, persistence       │
│ STTClient ────── WebSocket streaming (2 channels: "me" / "them")            │
│ LLMClient ────── streaming SSE (texto + imágenes + transcript + modo)       │
│ Auth/Updater ─── cluely-v2:// deep link, electron-updater (R2)              │
└──────────────▲───────────────────────────────────────────────▲──────────────┘
               │ IPC (contextBridge / preload)                 │
┌──────────────┴──────────── RENDERER (React) ─────────────────┴──────────────┐
│ Mic: getUserMedia → AudioWorklet → Silero VAD (onnxruntime-web WASM)        │
│ UI: barra flotante, panel de respuesta (markdown streaming), transcript,    │
│     selector de modo, ajustes, onboarding de permisos                       │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## 4. Funcionalidad clave 1: "Undetectable" (invisible en screen share)

### 4.1 Qué hace Cluely
- **[OBSERVADO]** Electron 40 expone `BrowserWindow.setContentProtection(true)`. En macOS eso asigna `NSWindow.sharingType = NSWindowSharingNone`, y en Windows llama a `SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)`. La ventana sigue visible para el usuario pero **no aparece en capturas ni en grabaciones** hechas con las APIs del sistema (Zoom, Meet, Teams, QuickTime, `screencapture`).
- **[OBSERVADO]** El addon `window-animations.node` exporta `disableWindowAnimations()`, que llama a `[NSWindow setAnimationBehavior:NSWindowAnimationBehaviorNone]`. Así se evitan los "flashes" de animación al mostrar u ocultar la ventana, que podrían delatarla.
- **[INFERIDO]** Para no dejar rastros visibles en la UI del sistema:
  - `app.dock.hide()` y `skipTaskbar: true`: sin icono en el Dock ni en la barra de tareas.
  - `setAlwaysOnTop(true, 'screen-saver')` + `setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true })`: sigue visible sobre apps a pantalla completa.
  - `focusable: false` / `setIgnoreMouseEvents(true, { forward: true })`: modo "click-through" que no roba el foco. Esto importa porque algunas plataformas de entrevista detectan el *blur* de pestaña.
  - Ventanas `frame: false`, `transparent: true`, `hasShadow: false`, `type: 'panel'` (NSPanel, que no activa la app).
  - El nombre del bundle/proceso ("Cluely (New)") **no se oculta**; un antiproctoring que liste procesos lo ve.

### 4.2 Implementación [DISEÑO]
```ts
// main/overlay.ts
import { app, BrowserWindow, screen } from 'electron';

export function createOverlay() {
  if (process.platform === 'darwin') app.dock?.hide();

  const { width } = screen.getPrimaryDisplay().workAreaSize;
  const win = new BrowserWindow({
    width: 720, height: 420, x: Math.round(width / 2 - 360), y: 20,
    frame: false, transparent: true, hasShadow: false, resizable: false,
    skipTaskbar: true, focusable: false,          // no roba foco
    type: process.platform === 'darwin' ? 'panel' : 'toolbar',
    alwaysOnTop: true, fullscreenable: false,
    webPreferences: { preload: PRELOAD, contextIsolation: true, sandbox: true },
  });

  win.setContentProtection(true);                         // ← núcleo del "undetectable"
  win.setAlwaysOnTop(true, 'screen-saver', 1);
  win.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true, skipTransformProcessType: true });
  win.setIgnoreMouseEvents(true, { forward: true });      // click-through por defecto
  // addon nativo propio (N-API, ~20 líneas de ObjC):
  // [(NSWindow*)handle setAnimationBehavior:NSWindowAnimationBehaviorNone];
  return win;
}
```
Addon de animaciones (Objective-C++, N-API), equivalente a `window-animations.node`:
```objc
Napi::Value DisableWindowAnimations(const Napi::CallbackInfo& info) {
  auto buf = info[0].As<Napi::Buffer<uint8_t>>();          // win.getNativeWindowHandle()
  NSView* view = *reinterpret_cast<NSView**>(buf.Data());
  dispatch_sync(dispatch_get_main_queue(), ^{
    [view.window setAnimationBehavior:NSWindowAnimationBehaviorNone];
  });
  return info.Env().Undefined();
}
```

### 4.3 Límites reales (para que el clon no prometa de más)
| Vector | ¿Se oculta? |
|---|---|
| Screen share de Zoom, Meet, Teams o el navegador (getDisplayMedia) | Normalmente **sí**, aunque depende del método de captura y de la versión de macOS/Windows. Hay que probarlo en cada combinación |
| `screencapture`, QuickTime, ScreenCaptureKit | En general sí; Apple ha cambiado este comportamiento entre versiones, así que hay que verificarlo en cada release |
| Cámara física apuntando al monitor / segundo observador | **No** |
| Software de proctoring con lista de procesos o detección de overlays | **No** (proceso visible, ventana enumerable con `CGWindowListCopyWindowInfo`) |
| Tráfico de red (MDM/proxy corporativo) | **No** |

---

## 5. Funcionalidad clave 2: captura de pantalla

### 5.1 Comportamiento [INFERIDO]
- Atajo global (p. ej. **⌘↩ "Ask"**): captura la pantalla activa y la envía al LLM junto con la transcripción reciente y el prompt del modo.
- Como la overlay tiene content protection, **se excluye de su propia captura**: no hace falta ocultarla antes de capturar.
- Algunas variantes de Cluely también capturan automáticamente cada N segundos o al detectar una pregunta.

### 5.2 Implementación [DISEÑO]
```ts
import { desktopCapturer, screen } from 'electron';

export async function captureActiveDisplay(): Promise<string> {
  const cursor = screen.getCursorScreenPoint();
  const display = screen.getDisplayNearestPoint(cursor);
  const { width, height } = display.size;
  const sf = display.scaleFactor;
  const sources = await desktopCapturer.getSources({
    types: ['screen'],
    thumbnailSize: { width: Math.round(width * sf), height: Math.round(height * sf) },
  });
  const src = sources.find(s => s.display_id === String(display.id)) ?? sources[0];
  // Redimensionar a ≤1568 px de lado largo y pasar a JPEG para reducir tokens y latencia
  const img = src.thumbnail.resize({ width: Math.min(1568, src.thumbnail.getSize().width) });
  return img.toJPEG(80).toString('base64');
}
```
- Permiso: `systemPreferences.getMediaAccessStatus('screen')`. Si devuelve `denied`, se abre `x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture`.
- Alternativa más rápida en macOS 14+: un helper Swift con **ScreenCaptureKit** (`SCScreenshotManager.captureImage`).

---

## 6. Funcionalidad clave 3: "Start session" y transcripción en vivo

### 6.1 Flujo [OBSERVADO para los binarios, INFERIDO para el orquestado]
```
[Start Session]
   ├─► SystemAudio: spawn audiotee --sample-rate 16000 --chunk-duration 0.2
   │        stdout → PCM 16 kHz mono → canal "THEM" (interlocutor)
   ├─► Mic (renderer): getUserMedia → AudioWorklet 16 kHz
   │        → Silero VAD (onnx/wasm) → segmentos de voz → canal "ME"
   ├─► STT streaming (WebSocket) × 2 canales → parciales + finales con timestamps
   ├─► Transcript buffer (rolling, últimos N min) → UI en vivo
   └─► Triggers:
         · manual (⌘↩)              → LLM(transcript + screenshot + modo)
         · auto (pregunta detectada) → sugerencia proactiva
[End Session] → kill audiotee, cerrar sockets, resumen + notas → persistir
```

### 6.2 Audio del sistema con `audiotee` [OBSERVADO]
- Herramienta open source (Swift) que usa **Core Audio Process Taps** (`AudioHardwareCreateProcessTap`, macOS 14.2+). **No necesita un driver virtual** como BlackHole.
- Opciones: `--sample-rate {8000…48000}`, `--chunk-duration 0.2`, `--include-processes PID…`, `--exclude-processes PID…` (para no capturarse a sí misma), `--mute`.
- Requiere `NSAudioCaptureUsageDescription`. La primera vez macOS muestra el prompt de "System Audio Recording".
```ts
import { spawn } from 'node:child_process';
const tee = spawn(AUDIOTEE_PATH, ['--sample-rate', '16000', '--chunk-duration', '0.1',
                                  '--exclude-processes', String(process.pid)]);
tee.stdout.on('data', (pcm: Buffer) => stt.them.send(pcm));   // s16le mono
tee.stderr.on('data', d => log.debug('[audiotee]', d.toString())); // eventos/metadata
```
- **Windows:** WASAPI loopback (se puede hacer con `getDisplayMedia({ audio: true })` + `setDisplayMediaRequestHandler({ audio: 'loopback' })` de Electron, o con sox).
- **sox** se incluye como fallback para la captura del micrófono y la conversión de formato.

### 6.3 Micrófono y VAD [OBSERVADO para los assets]
- `@ricky0123/vad-web` con el modelo **`silero_vad_legacy.onnx`**, ejecutado por `onnxruntime-web` (WASM SIMD threaded). De ahí vienen los entitlements `allow-jit` y `unsigned-executable-memory`.
- Uso: recortar el silencio antes de enviar al STT (ahorra coste), detectar turnos de habla y disparar sugerencias automáticas cuando el interlocutor termina una pregunta.
```ts
import { MicVAD } from '@ricky0123/vad-web';
const vad = await MicVAD.new({
  baseAssetPath: '/vad/', onnxWASMBasePath: '/ort/',
  model: 'legacy',
  onSpeechStart: () => ui.setSpeaking('me', true),
  onSpeechEnd: (audio: Float32Array) => stt.me.sendFinalSegment(audio), // 16 kHz
});
vad.start();
```

### 6.4 STT en streaming [DISEÑO; el proveedor real no está verificado]
- Opciones: **Deepgram Nova-3** (WebSocket, diarización, ~300 ms), AssemblyAI Universal-Streaming, OpenAI Realtime/gpt-4o-transcribe, o **whisper.cpp** local si se busca privacidad u operar offline.
- **Dos streams separados** (ME / THEM) simplifican la diarización: el canal ya indica quién habla.
- Modelo de datos:
```ts
type Utterance = { id: string; speaker: 'me' | 'them'; text: string;
                   start: number; end: number; final: boolean };
type Session = { id: string; mode: ModeId; startedAt: number; endedAt?: number;
                 utterances: Utterance[]; screenshots: { ts: number; b64: string }[];
                 aiTurns: { ts: number; prompt: string; answer: string }[] };
```

### 6.5 Detección de preguntas y respuesta [DISEÑO]
1. Al recibir un `final` del canal THEM, una heurística rápida (`?`, interrogativas, fin de turno por VAD de > 700 ms) o un LLM pequeño clasifica si es una pregunta.
2. Si lo es, se lanza `LLM.stream({ system: mode.prompt, transcript: últimos 2–5 min, screenshot?: opcional })`.
3. Los tokens se muestran en streaming en la overlay. El objetivo es que el primer token llegue en menos de 1,5 s.

---

## 7. Funcionalidad clave 4: modos

### 7.1 Concepto [INFERIDO a partir del producto público]
Un "modo" es un **perfil de contexto**: un system prompt, documentos adjuntos (CV, job description, notas del producto), un estilo de respuesta y ajustes de disparo automático. Los típicos en Cluely:

| Modo | Contexto | Salida |
|---|---|---|
| General / Assistant | — | Respuesta directa a lo que hay en pantalla o se dice |
| Interview / Entrevista | CV + JD | Respuestas en primera persona, estructura STAR, código si hay un problema en pantalla |
| Sales / Ventas | Producto, pricing, objeciones | Rebatir objeciones, siguiente pregunta, datos |
| Meeting / Reunión | Agenda | Notas, action items, "¿qué me he perdido?" |
| Recruiting / Lectures / Custom | Libre | Plantilla editable por el usuario |

### 7.2 Implementación [DISEÑO]
```ts
type Mode = {
  id: string; name: string;
  systemPrompt: string;
  contextDocs: { name: string; text: string }[];   // RAG simple o inyección directa
  autoSuggest: boolean;                              // proactivo al detectar pregunta
  includeScreenshot: 'never' | 'onAsk' | 'always';
  responseStyle: 'bullets' | 'script' | 'code';
  quickActions: { label: string; prompt: string }[]; // "What should I say?", "Follow-up questions", "Recap"…
};
```
Se guardan en `userData/modes.json` (o en el backend si hay cuenta). Se cambia de modo desde la barra o con un atajo.

---

## 8. Atajos globales [INFERIDO de la documentación pública; conviene verificarlos en la app]

| Atajo (macOS) | Acción |
|---|---|
| ⌘ \ | Mostrar/ocultar la overlay |
| ⌘ ↩ | "Ask": screenshot + contexto → LLM |
| ⌘ ⇧ ↑/↓/←/→ | Mover la ventana sin ratón |
| ⌘ R | Limpiar o reiniciar la conversación |
| ⌘ ⇧ (o clic) | Alternar click-through ↔ interactivo para escribir |

Implementación: `globalShortcut.register(...)`. Los atajos deben funcionar sin que la app tenga el foco.

---

## 9. Capa LLM [DISEÑO]
- Llamada multimodal en streaming con imagen (JPEG base64), transcript y prompt del modo. Un candidato natural es **Claude** (`claude-sonnet-5-5` para latencia/coste y `claude-opus-5-5` para razonamiento difícil), aunque cualquier LLM con visión sirve.
- **Recomendado:** pasar las llamadas por un **backend propio** (las API keys no deben ir dentro del cliente). Cluely casi seguro usa su backend, autenticado con el deep link `cluely-v2://`.
- Prompt caching del system prompt y los documentos del modo para reducir latencia y coste.

---

## 10. Plataforma, distribución y otros
| Tema | Cómo replicarlo |
|---|---|
| Build | `electron-builder`, `asar: true`, `asarUnpack` para los `.node`, `extraResources` para audiotee/sox/vad |
| Firma | Developer ID + **notarización** + hardened runtime con los 4 entitlements de §2 |
| Auto-update | `electron-updater` + bucket S3/R2 (`app-update.yml`) |
| Login | OAuth en el navegador → `myapp://auth?token=…` → `app.setAsDefaultProtocolClient` |
| UI | React + Tailwind; `electron-liquid-glass` (MIT) para el efecto vidrio en macOS 26 |
| Onboarding | Comprobar en orden Micrófono → Screen Recording → System Audio, con deep links a Ajustes |
| Persistencia | SQLite (`better-sqlite3`) en `userData` para sesiones, transcripts y modos |

---

## 11. Roadmap sugerido

| Fase | Entregable | Tiempo |
|---|---|---|
| 0 | Esqueleto Electron + overlay protegida + hotkeys + addon de animaciones | 2–3 días |
| 1 | Screenshot → LLM streaming → UI markdown | 2–3 días |
| 2 | audiotee + mic + VAD → STT streaming de 2 canales → transcript en vivo | 1 semana |
| 3 | Sesiones (start/stop, persistencia, resumen final) + modos | 1 semana |
| 4 | Auth, backend proxy, auto-update, firma/notarización, Windows | 2–3 semanas |

## 12. Riesgos y consideraciones
- **Legal y ética:** usar la app para ocultar asistencia en entrevistas, exámenes o reuniones puede violar las políticas de terceros y, en algunas jurisdicciones, las leyes de **consentimiento de grabación** (two-party consent). Conviene un aviso claro en el onboarding.
- **Propiedad intelectual:** no copiar el nombre, el logo, el código del `app.asar` ni los prompts de Cluely. Los componentes de terceros citados (audiotee, vad-web, onnxruntime, electron-liquid-glass, sox) son open source; hay que revisar sus licencias (sox es GPL/LGPL, ojo al redistribuirlo).
- **Fragilidad del "undetectable":** depende de cambios de Apple y Microsoft en las APIs de captura. Hay que tener una matriz de pruebas por cada release del sistema operativo.
- **Privacidad:** se maneja audio y pantalla de terceros. Hace falta cifrado en tránsito, retención mínima y opción local (whisper.cpp).

## 13. Pendiente para completar el análisis
Para verificar los puntos **[INFERIDO]** (prompts y nombres exactos de los modos, endpoints del backend, proveedor de STT/LLM, atajos exactos) falta inspeccionar el JS de `Resources/app.asar`. Esa extracción no se hizo en esta revisión.
