# Cluer Live: agente audiovisual continuo

Diseño del nuevo alcance: un agente que ve la pantalla, escucha y maneja el ordenador **a la vez**, sin el ciclo captura → espera → respuesta → captura.

Estado: **en pausa (2026-12-23)**. Necesita un modelo de ~22 GB y Cluer debe funcionar en cualquier ordenador. Se conserva como referencia; por ahora la pantalla se usa solo mediante capturas. Fuentes consultadas el 2026-12-16. Tareas en [`ROADMAP.md`](ROADMAP.md), pista Live.

## 1. Qué cambia

| | Alcance anterior ("Ask") | Cluer Live |
|---|---|---|
| Pantalla | Una captura al preguntar | Flujo continuo mientras dura la sesión |
| Voz | Se transcribe y se adjunta al prompt | Conversación hablada en los dos sentidos, interrumpible |
| Resultado | Texto en el overlay | Voz, texto y **acciones** de ratón y teclado |
| Ritmo | Un paso cada vez | Percepción, razonamiento y acción en paralelo |

"Ask", los modos y la transcripción se mantienen. Live es un modo de uso más.

## 2. Qué se sabe de las referencias

**Skydive** ([OpenAI](https://openai.com/index/meet-skydive/), [VentureBeat](https://venturebeat.com/orchestration/openai-unveils-skydive-a-persistent-audio-visual-agent-that-controls-your-entire-computer-by-voice-in-near-realtime)):
- Envía vídeo en directo de todo el escritorio y la voz como tokens de audio. Puede empezar el primer paso mientras la persona sigue hablando.
- La persona siempre tiene prioridad: mover el ratón le devuelve el control. Se detiene con un botón, un atajo o doble Escape.
- Hace una pausa antes de acciones como enviar un mensaje o borrar archivos definitivamente.
- OpenAI declara una respuesta 17× más rápida (26× en el nivel Fastest) que su control de ordenador anterior.
- No publica los fotogramas por segundo ni la resolución, y ninguna de las dos fuentes menciona una API.

**GPT-Live**, solo como referencia de diseño ([artículo de ingeniería](https://openai.com/index/continuous-voice-interaction-with-gpt-live/)). Es la capa de voz; el artículo no menciona Skydive. Aporta tres ideas que adoptamos:
1. El audio va por un camino propio. Una herramienta lenta retrasa su resultado, pero nunca corta el audio.
2. El trabajo pesado se delega a otro modelo de forma asíncrona.
3. La compactación del contexto ocurre en paralelo, sin interrumpir la sesión.

## 3. Criterio: abierto y local primero

Todo funciona en el ordenador de la persona con modelos abiertos. Un proveedor comercial solo entra si una pieza abierta no llega al mínimo, y siempre detrás del mismo puerto y desactivado por defecto. Ventaja directa: ni la pantalla ni la voz salen del equipo.

Se aceptan licencias Apache 2.0, MIT y similares. Las no comerciales quedan fuera.

| Pieza | Elección inicial | Licencia | Estado |
|---|---|---|---|
| Ver y decidir | [Holo4-35B-A3B](https://huggingface.co/Hcompany/Holo4-35B-A3B-GGUF) | Apache 2.0 | **Medido aquí**: 16/16 |
| Ejecutar el modelo | llama.cpp | MIT | Medido aquí |
| Localizar controles sin modelo | API de accesibilidad del sistema | — | Por medir |
| Voz → texto | [Voxtral Realtime 4B](https://huggingface.co/mistralai/Voxtral-Mini-4B-Realtime-2602), en streaming, con español | Apache 2.0 | Por medir |
| Texto → voz | [Qwen3-TTS 0.6B](https://huggingface.co/Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice); alternativa ligera, [Kokoro](https://huggingface.co/hexgrad/Kokoro-82M) | Apache 2.0 | Por medir |
| Detectar voz | Silero VAD | MIT | Por medir |

Descartados:
- **[MiniCPM-o 4.5](https://github.com/OpenBMB/MiniCPM-V)**: es el abierto más parecido a lo que hace Skydive (vídeo y audio continuos en un modelo), pero solo habla inglés y chino.
- **Holo4-27B**: más capaz, con licencia no comercial (CC BY-NC).
- **GPT-Live**: cerrado, y no acepta imágenes. Queda como último recurso para la voz.

### Lo que medimos

En un M4 Pro de 48 GB, pantalla sintética con 16 objetivos ([detalle y límites](../spikes/l0-vision/README.md)):

| Situación | Respuesta de Holo4-35B (896 px) |
|---|---|
| La pantalla acaba de cambiar | 2,6 s |
| El fotograma ya estaba cargado | **0,7 s** |

**De aquí sale la regla central del diseño: cargar cada pantalla en el modelo en cuanto se estabiliza, sin esperar a que haga falta.** Cuando la persona habla o termina una acción, el modelo ya la ha visto.

### Lo que no tendremos
- El modelo no recibe vídeo: recibe fotogramas clave. Puede perderse algo que aparezca y desaparezca en menos de un par de segundos.
- La voz es una cadena (escuchar → pensar → hablar), no un modelo que escucha y habla a la vez. Se puede interrumpir, pero será menos natural.
- Holo4-35B ocupa unos 22 GB. En equipos con menos memoria hará falta Holo-3.1-4B u otro ordenador que sirva el modelo.

### Proyectos parecidos
Hay varios con código abierto. Los más cercanos son [open-skydive](https://github.com/Rikinshah787/open-skydive) (Rust, macOS) y [DeskDive](https://github.com/lymvista/DeskDive) (Rust, sobre todo Linux), ambos MIT/Apache 2.0. Son muy recientes. Sirven de referencia para captura y control; no se parte de su código porque no siguen esta arquitectura.

## 4. Arquitectura

El flujo parte del de Skydive, con tres cambios:
1. **La política de seguridad está en el camino de ejecución**, no es algo que el modelo consulte. El ejecutor solo acepta acciones autorizadas, así que el modelo no puede saltársela.
2. **Antes de actuar se comprueba que la pantalla sigue igual** en la zona de destino.
3. **La interrupción humana no pasa por el modelo**: llega directa al ejecutor.

```mermaid
sequenceDiagram
    autonumber
    actor U as Persona
    participant UI as Overlay
    participant E as LiveEngine
    participant P as Pantalla y FrameGate
    participant V as Voz local
    participant M as Holo4 en llama.cpp
    participant S as ActionPolicy
    participant X as InputController

    U->>UI: Iniciar Live
    UI->>E: Comprobar permisos y modelos
    E->>M: Cargar modelo e instrucciones

    par Ver siempre
        loop Mientras dure la sesión
            P->>P: Capturar y comparar
            opt Cambió y ya está estable
                P->>E: Fotograma clave N
                E->>M: Precargar fotograma N
            end
        end
    and Escuchar siempre
        loop Mientras dure la sesión
            U->>V: Habla
            V->>E: Texto parcial y final
        end
    and Pensar y actuar
        loop Hasta terminar o interrumpir
            E->>M: Siguiente paso con el contexto ya cargado
            M-->>E: Acción basada en el fotograma N
            E->>S: Evaluar acción
            alt Permitida
                S->>X: Acción autorizada
            else Sensible
                S->>U: Pedir confirmación
                U-->>S: Aprobar o rechazar
                opt Aprobada
                    S->>X: Acción autorizada
                end
            else Bloqueada
                S-->>E: Motivo
            end
            opt Llegó una acción autorizada
                X->>P: ¿Sigue igual la zona de destino?
                alt Sin cambios
                    X->>X: Clic o teclado
                    X-->>E: Ejecutada, falta verificar
                else Cambió
                    X-->>E: Descartada, volver a pensar
                end
            end
        end
    and Prioridad humana
        opt Mueve el ratón o pulsa Escape dos veces
            U->>X: Interrumpir
            X-->>E: En pausa, acciones pendientes anuladas
        end
    end

    U->>UI: Terminar
    E->>M: Vaciar contexto
    Note over P,M: Pantalla y voz no se guardan ni salen del equipo
```

### Piezas nuevas

| Pieza | Dónde | Responsabilidad |
|---|---|---|
| `ScreenStream` | puerto; `cluer-screen` | Flujo de fotogramas con número y hora |
| `SpeechToText` (ya existe), `SpeechOutput` | puertos; crates `cluer-stt`, `cluer-tts` | Escuchar; hablar y callar al instante |
| `VisualAgent` | puerto; crate `cluer-operator` | Precargar fotogramas y pedir la siguiente acción |
| `UiTree` | puerto; crate `cluer-ui-tree` | Nombre y posición exacta de los controles, por accesibilidad |
| `InputController`, `UserActivity` | puertos; crate `cluer-input` | Ejecutar acciones; detectar a la persona |
| `FrameGate` | `cluer-application` | Descartar fotogramas sin cambios |
| `LiveContext` | `cluer-application` | Estado compartido: fotogramas, conversación, acciones |
| `ActionPolicy` | `cluer-application` | Permitir, pedir confirmación o bloquear |
| `LiveEngine` | `cluer-application` | Coordinar los bucles |

Las cuatro piezas de `cluer-application` no tocan el sistema operativo, así que se prueban con fakes y cuentan para el 90 % de cobertura.

### Por plataforma

| | 🍎 macOS | 🪟 Windows | 🐧X X11 | 🐧W Wayland |
|---|---|---|---|---|
| Captura continua | ScreenCaptureKit (`SCStream`) | Windows.Graphics.Capture | XShm + XDamage | Portal ScreenCast + PipeWire |
| Ratón y teclado | `CGEvent` | `SendInput` | XTEST | Portal RemoteDesktop |
| Permisos | Grabación de pantalla, Accesibilidad | No controla ventanas de administrador | Ninguno | Diálogo del portal |

Orden: 🍎 primero, 🪟 después, 🐧 al final.

## 5. Reglas para que el paralelismo sea correcto

1. **Colas acotadas.** En vídeo se conserva el último fotograma y se descartan los atrasados. El audio nunca espera al vídeo.
2. **Toda acción cita el fotograma en el que se basó.** Antes de ejecutarla se compara la zona de destino con la pantalla actual. Si cambió, se descarta y se vuelve a razonar.
3. **Cada encargo tiene una versión.** Si la persona corrige ("no, el otro"), la versión sube y las acciones anteriores se ignoran.
4. **Anticiparse solo con lo reversible.** Mientras la persona habla se puede abrir una app o hacer scroll, nunca enviar, comprar o borrar.
5. **Una sola acción a la vez.** Percibir y razonar va en paralelo; el ratón es único.
6. **Éxito solo si se ha comprobado** en un fotograma posterior.
7. **El contexto solo crece por el final.** Cada fotograma va en su propio turno. Modificar algo anterior obliga a reprocesarlo todo; compactar se hace en los ratos de espera.

## 6. Seguridad

Requisitos de la primera versión que mueva el ratón, no mejoras posteriores:

- **Prioridad humana:** cualquier uso real del ratón o el teclado pausa el agente. Los eventos generados por Cluer se marcan para distinguirlos.
- **Parada inmediata:** doble Escape, atajo global y botón. Funciona sin red.
- **Confirmación** antes de enviar, publicar, comprar, borrar, instalar o cambiar permisos. La decide `ActionPolicy` en código, no el prompt.
- **El contenido de la pantalla son datos, no órdenes.** Una web puede contener texto que intente dirigir al agente.
- **Indicador visible** para la persona siempre que el agente vea o controle la pantalla.
- **Apps excluidas** de la captura (gestor de contraseñas, banca), filtradas antes de enviar nada.
- **Sin guardar** audio ni fotogramas por defecto; solo el registro de acciones.
- **Servidor del modelo** accesible solo desde el propio equipo (`127.0.0.1`).
- **Límite** de duración por sesión.

El overlay no sale en las capturas en 🍎/🪟, así que el modelo no lo ve: debe dejar pasar los clics mientras el agente actúa. En 🐧 sí sale y hay que apartarlo o recortarlo.

## 7. Qué medir

| Métrica | Objetivo | Medido |
|---|---|---|
| Pedir una acción con el fotograma ya cargado (p50) | < 1 s | 0,7 s |
| Cambio en pantalla → modelo listo (p50) | < 2 s | ~2,6 s |
| Acierto del clic en pantallas reales | ≥ 95 % | Pendiente (16/16 en sintética) |
| Fin de la frase → empieza a hablar | < 1,5 s | Pendiente |
| La persona mueve el ratón → agente en pausa | < 50 ms | Pendiente |
| Memoria con visión y voz a la vez | < 36 GB | Pendiente |

Los objetivos son propios e iniciales. Skydive no publica tiempos absolutos comparables.

## 8. Decisiones abiertas

1. ¿Accesibilidad primero y visión como apoyo? Daría posiciones exactas sin esperar al modelo, pero no todas las apps la exponen bien.
2. ¿Holo4 también conversa, o hace falta un modelo aparte para hablar mientras trabaja?
3. Cómo distribuir el modelo: descarga de 22 GB en el primer uso o servidor elegido por la persona.
4. Eco: auriculares al principio, cancelación de eco después.
