# Transcripción en tiempo real

## Diseño: Strategy + Factory

```
                 SttSettings (proveedor, idiomas)     SecretStore (llavero del SO)
                              │                                │
                              ▼                                ▼
 UI / cluer-cli  ──►  SttCatalog (cluer-application) ── lee la API key ──┐
                              │ build()                                   │
                              ▼                                           │
              SttProvider  (factory, uno por proveedor) ◄─────────────────┘
                              │ create(settings, key)
                              ▼
              SpeechToText (strategy)  ── open(canal, 16 kHz) ──►  SttSession
                                                                  ├─ audio:  AudioSink   (send / finish)
                                                                  └─ events: Stream<TranscriptEvent>
```

- **Strategy (`SpeechToText`)**: el resto de la app no sabe qué proveedor transcribe. Cambiar de Soniox a
  Deepgram o a un modelo local es cambiar un valor de `SttSettings.provider`.
- **Factory (`SttProvider`)**: cada proveedor se describe (`info()`: nombre, nube/local, si necesita clave,
  web para conseguirla) y se construye a sí mismo. La UI lista `SttCatalog::list()` y no tiene casos especiales.
- **`start_transcription`** une cualquier fuente de audio (`Receiver<AudioFrame>`) con cualquier proveedor.

## API keys: cifradas por el sistema operativo

La clave la paga y pone la persona usuaria. Cluer **no** inventa su propio cifrado (habría que guardar la
contraseña de descifrado en algún sitio): usa el llavero del sistema, que cifra con la sesión del usuario.

| SO | Dónde queda | Cómo verla/borrarla a mano |
|---|---|---|
| macOS | Keychain, servicio `app.cluer.Cluer` | Acceso a Llaveros → buscar "cluer" |
| Windows | Credential Manager (DPAPI) | Administrador de credenciales → Credenciales de Windows |
| Linux | Secret Service (GNOME Keyring / KWallet) | Seahorse ("Contraseñas y claves") |

Garantías en el código:
- Tipo `Secret`: su `Debug` imprime `Secret(***)` y el valor se borra de memoria (`zeroize`) al soltarlo.
- Soniox recibe la clave en la cabecera `Authorization` (marcada como sensible), nunca en el JSON de inicio.
- Ningún log ni mensaje de error incluye la clave.

## Uso desde la terminal (mientras no hay UI)

```bash
cargo run -p cluer-cli -- stt proveedores
cargo run -p cluer-cli -- stt guardar-clave soniox        # pide la clave sin mostrarla
cargo run -p cluer-cli -- stt probar                      # micrófono, Ctrl+C para terminar
cargo run -p cluer-cli -- stt probar --wav charla.wav --idiomas es,en
cargo run -p cluer-cli -- stt borrar-clave soniox
```
El micrófono es nativo (`cpal`), sin programas extra. La primera vez macOS pedirá permiso de micrófono a la terminal.

## Proveedores

| id | Tipo | Estado | Notas |
|---|---|---|---|
| `soniox` | nube | ✅ | `stt-rt-v6`, PCM s16le 16 kHz mono, detección de fin de frase, keepalive cada 15 s |
| `local` | local | ✅ Parakeet v3, Canary 180M Flash, Whisper Small y Turbo | Sin internet ni API key; el modelo lo descarga la persona (no viene con Cluer) |
| `deepgram` | nube | pendiente | |

### Soniox: cosas a saber
- Se cobra por **duración del stream abierto**, no por voz: cerrar la sesión cuando no se usa.
- Una sesión dura como máximo 300 min (error 413); errores 401/403 → clave inválida o sin permiso, 402 → sin saldo.
- Fin de stream: se envía un mensaje de texto vacío y se leen tokens hasta `{"finished": true}`.

### Modelo local: cosas a saber
- **Cluer no trae modelos**, para seguir siendo ligero. Se descargan en Ajustes → «Modelos en este equipo» a
  `<datos>/cluer/models/<carpeta>` (macOS: `~/Library/Application Support/cluer/models/`), y solo se usan de ahí.
- Catálogo (`local/models.rs`): repositorio de Hugging Face, **revisión fija** (y anteriores de respaldo, porque los
  repos reescriben su historia), y **tamaño + SHA-256** de cada archivo. Datos tomados de Freefall.
- Descarga (`local/download.rs`): cada archivo va a `<nombre>.part` y solo toma su nombre si el hash cuadra; una
  descarga cortada nunca cuenta como instalada. Antes de ir a la red se **copia** de Freefall o Handy si tienen el
  mismo archivo (comprobando el hash); esas carpetas no se tocan nunca.
- Todos van sobre ONNX Runtime **en la CPU** (va dentro del binario, con `parakeet-rs`). Las sesiones propias
  (`local/onnx.rs`) piden `PreferCPU`: si no, `ort` registra CoreML en macOS, que no admite tensores vacíos
  (Canary falla) y cambia los números lo bastante para que Whisper deje de oír.

| Modelo | Motor | Tamaño | Idioma | Parciales | 14 s de conversación (M4 Pro) |
|---|---|---|---|---|---|
| Parakeet v3 (int8) | `parakeet-rs` | 670 MB | lo detecta (25 europeos) | cada 1 s | tiempo real, 1,1 GB de RAM |
| Canary 180M Flash (mix) | `canary.rs` | 583 MB | **fijo**: el primero de Ajustes entre en/de/es/fr | cada 1 s | tiempo real, 0,9 GB |
| Whisper Small (q4) | `whisper.rs` | 300 MB | uno de Ajustes, o lo detecta entre ellos | cada 3 s | casi tiempo real, 1,8 GB |
| Whisper Turbo (q4) | `whisper.rs` | 760 MB | igual | ninguno | ~5 s por frase, 3 GB |

- Canary traduce lo que no está en su idioma fijo (oye inglés y escribe español si el idioma es `es`), y a veces
  devuelve vacío en frases sintéticas; `onnx-asr` hace lo mismo con los mismos archivos.
- Whisper usa los pesos **q4** de `onnx-community` (no los uint8 de Freefall): menos peso, igual de bien.
  Mira siempre 30 s de audio (`mel.rs`), así que cada parcial cuesta lo mismo que una frase entera.
- No transcriben en streaming. `segmenter.rs` detecta la voz por energía (umbral que sigue al ruido de fondo),
  re-transcribe lo dicho cada poco (parcial, según el modelo) y cierra la frase tras **0,7 s** de pausa o a los
  25 s (final). Si el modelo va atrasado, se salta parciales viejos; los finales nunca se pierden.
- Un solo modelo en memoria para las dos sesiones (Yo / Ellos), cargado al abrir la primera; cambiar de modelo o de
  idiomas lo recarga. Probar a mano: `cluer-cli stt probar --proveedor local --modelo whisper-small --wav a.wav`.

## Añadir un proveedor (p. ej. Deepgram)

1. `crates/cluer-stt/src/deepgram/`:
   - `protocol.rs`: mensajes y conversión a `TranscriptEvent`. **Sin E/S**, con tests (ver `soniox/protocol.rs`).
   - `client.rs`: transporte (WebSocket). Implementa `AudioSink` y devuelve `SttSession`.
   - `mod.rs`: `DeepgramProvider` (`SttProvider`) + el `SpeechToText`.
   - `tests.rs`: contra un servidor falso local (ver `soniox/tests.rs`). Sin red ni clave real.
2. Añadir `Arc::new(DeepgramProvider::default())` en `cluer_stt::providers()`.
3. `cargo xtask ci`. Nada más: dominio, casos de uso, almacén de claves y UI no cambian.

Para el modelo local, igual pero `kind: ProviderKind::Local` y `needs_api_key: false`.
