#!/usr/bin/env python3
"""L0 (prototipo desechable): ¿dónde haría clic un modelo de visión local y cuánto tarda?

Usa una pantalla SINTÉTICA: no captura la pantalla real ni ejecuta ningún clic.
Requiere Pillow y un `llama-server` ya arrancado (ver README.md).
Uso: bench.py <url> <etiqueta> [ancho ...]
"""
import base64, io, json, re, statistics, sys, time, urllib.request
from PIL import Image, ImageDraw, ImageFont

W, H = 1728, 1117  # resolución lógica de un MacBook Pro de 16"
FONT = "/System/Library/Fonts/Helvetica.ttc"
SCHEMA = {"type": "object", "required": ["x", "y"], "properties": {
    k: {"type": "integer", "minimum": 0, "maximum": 1000} for k in "xy"}}
PROMPT = ("Localize an element on the GUI image according to the provided target and output a click "
          "position.\n" + json.dumps(SCHEMA) + "\nTarget: ")


def build_screen(clock="10:41"):
    """Devuelve (imagen, [(descripción, caja)])."""
    im = Image.new("RGB", (W, H), "#5b7fa6")
    d = ImageDraw.Draw(im)
    f, small = ImageFont.truetype(FONT, 15), ImageFont.truetype(FONT, 12)
    targets = []

    def item(desc, box, label, fill=None, color="#222", font=f):
        if fill:
            d.rounded_rectangle(box, 6, fill=fill, outline="#bbb")
        d.text(((box[0] + box[2]) / 2, (box[1] + box[3]) / 2), label, fill=color, font=font, anchor="mm")
        if desc:
            targets.append((desc, box))

    d.rectangle((0, 0, W, 26), fill="#ececec")
    for i, m in enumerate(["Correo", "Archivo", "Edición", "Visualización", "Ventana", "Ayuda"]):
        item(f"el menú '{m}' de la barra superior" if m in ("Archivo", "Ventana") else None,
             (20 + i * 105, 2, 120 + i * 105, 24), m)
    d.text((W - 60, 13), clock, fill="#222", font=f, anchor="mm")

    # Ventana de correo
    d.rounded_rectangle((60, 60, 1060, 900), 10, fill="white", outline="#888")
    d.rectangle((60, 100, 260, 890), fill="#f1f2f4")
    for i, m in enumerate(["Recibidos", "Destacados", "Enviados", "Borradores", "Papelera"]):
        item(f"la carpeta '{m}'" if m in ("Enviados", "Papelera") else None,
             (70, 120 + i * 40, 250, 152 + i * 40), m)
    item("el botón 'Redactar'", (280, 70, 390, 96), "Redactar", "#2f6fde", "white")
    item("el campo de búsqueda del correo", (700, 70, 1040, 96), "Buscar en el correo", "#f4f4f4", "#888")
    people = ["Ana Ruiz", "Banco Norte", "Luis Pérez", "Equipo Diseño", "Marta Gil", "Soporte", "Pablo Sanz"]
    for i, p in enumerate(people):
        y = 110 + i * 70
        d.line((270, y + 66, 1050, y + 66), fill="#e4e4e4")
        d.text((320, y + 14), p, fill="#111", font=f)
        d.text((320, y + 38), "Te envío los detalles de la reunión del martes", fill="#777", font=small)
        box = (284, y + 22, 300, y + 38)
        d.rectangle(box, outline="#777")
        if p in ("Luis Pérez", "Soporte"):
            targets.append((f"la casilla de selección del mensaje de {p}", box))
        item(f"el botón 'Archivar' del mensaje de {p}" if p in ("Ana Ruiz", "Marta Gil") else None,
             (960, y + 20, 1035, y + 42), "Archivar", "#f4f4f4", font=small)

    # Diálogo de ajustes
    d.rounded_rectangle((1110, 180, 1680, 620), 10, fill="#fbfbfb", outline="#888")
    d.text((1395, 205), "Ajustes de red", fill="#111", font=f, anchor="mm")
    for i, t in enumerate(["Wi-Fi", "Bluetooth", "Modo avión", "Cortafuegos"]):
        y = 250 + i * 60
        d.text((1140, y), t, fill="#222", font=f)
        box = (1600, y - 4, 1644, y + 20)
        d.rounded_rectangle(box, 12, fill="#34c759" if i % 2 == 0 else "#ccc")
        if t in ("Bluetooth", "Cortafuegos"):
            targets.append((f"el interruptor de {t}", box))
    item("el botón 'Cancelar' del diálogo de ajustes", (1440, 570, 1540, 600), "Cancelar", "#eee")
    item("el botón 'Aplicar' del diálogo de ajustes", (1555, 570, 1655, 600), "Aplicar", "#2f6fde", "white")

    # Dock
    d.rounded_rectangle((500, 1040, 1230, 1106), 16, fill="#dfe6ee")
    for i, (n, c) in enumerate([("Notas", "#f7d046"), ("Música", "#fa3e54"), ("Mapas", "#55b96a"),
                                ("Código", "#3478f6"), ("Fotos", "#a56de2")]):
        item(f"el icono '{n}' del dock" if n in ("Música", "Código") else None,
             (540 + i * 135, 1048, 640 + i * 135, 1098), n, c, "white")
    return im, targets


def data_uri(im):
    buf = io.BytesIO()
    im.save(buf, "JPEG", quality=85)
    return "data:image/jpeg;base64," + base64.b64encode(buf.getvalue()).decode()


def ask(url, images, target, max_tokens=40):
    """Cada imagen va en su propio turno: así el servidor puede reutilizar las anteriores."""
    messages = []
    for im in images:
        messages += [{"role": "user", "content": [{"type": "image_url", "image_url": {"url": data_uri(im)}}]},
                     {"role": "assistant", "content": "ok"}]
    messages.append({"role": "user", "content": PROMPT + target})
    body = {"temperature": 0, "max_tokens": max_tokens, "cache_prompt": True, "messages": messages,
            "chat_template_kwargs": {"enable_thinking": False},
            "response_format": {"type": "json_schema", "json_schema": {"name": "p", "schema": SCHEMA}}}
    req = urllib.request.Request(url + "/v1/chat/completions", json.dumps(body).encode(),
                                 {"Content-Type": "application/json"})
    t = time.perf_counter()
    with urllib.request.urlopen(req, timeout=180) as r:
        out = json.load(r)
    ms = (time.perf_counter() - t) * 1000
    nums = [int(n) for n in re.findall(r"-?\d+", out["choices"][0]["message"]["content"])]
    return (nums[0] / 1000, nums[1] / 1000) if len(nums) >= 2 else (-1, -1), ms


def shrink(im, width):
    return im.resize((width, round(im.height * width / im.width)), Image.LANCZOS)


def crop_box(box, i, w=480, h=320):
    """Recorte que contiene el objetivo, descentrado de forma distinta en cada caso."""
    fx, fy = (0.2, 0.5, 0.8)[i % 3], (0.7, 0.3)[i % 2]
    x = min(max(0, int((box[0] + box[2]) / 2 - w * fx)), W - w)
    y = min(max(0, int((box[1] + box[3]) / 2 - h * fy)), H - h)
    return x, y, x + w, y + h


def run(url, label, width, case):
    """nuevo: pantalla completa sin caché. precargado: ya estaba en el contexto.
    recorte: solo la zona que ha cambiado, sin contexto.
    contexto+recorte: el escritorio vacío ya estaba en el contexto y se añade la zona que ha cambiado."""
    _, targets = build_screen()
    times, misses = [], []
    base = Image.new("RGB", (W, H), "#5b7fa6") if case == "contexto+recorte" else build_screen("10:41")[0]
    base = shrink(base, width)
    context, suffix = ([base], " (in the last image)") if case == "contexto+recorte" else ([], "")
    if case != "nuevo":
        ask(url, [base], "calentamiento")
    for i, (desc, box) in enumerate(targets):
        if "recorte" in case:
            region = crop_box(box, i)
            (fx, fy), ms = ask(url, context + [build_screen()[0].crop(region)], desc + suffix)
            x, y = region[0] + fx * (region[2] - region[0]), region[1] + fy * (region[3] - region[1])
        else:
            im = base if case == "precargado" else shrink(build_screen(f"11:{i:02d}")[0], width)
            (fx, fy), ms = ask(url, [im], desc)
            x, y = fx * W, fy * H
        times.append(ms)
        if not (box[0] <= x <= box[2] and box[1] <= y <= box[3]):
            misses.append(desc)
    times.sort()
    print(json.dumps({"modelo": label, "ancho": width, "caso": case,
                      "aciertos": f"{len(times) - len(misses)}/{len(times)}",
                      "p50_ms": round(statistics.median(times)), "max_ms": round(times[-1]),
                      "fallos": misses}, ensure_ascii=False), flush=True)


if __name__ == "__main__":
    url, label = sys.argv[1], sys.argv[2]
    if url == "preview":
        build_screen()[0].save(label)
        sys.exit()
    ask(url, [build_screen("00:00")[0]], "calentamiento")
    for n, w in enumerate(map(int, sys.argv[3:] or ["1280"])):
        for case in ("nuevo", "precargado", "recorte", "contexto+recorte"):
            if case == "recorte" and n > 0:
                continue  # no depende del ancho: repetirlo mediría la caché
            run(url, label, w, case)
