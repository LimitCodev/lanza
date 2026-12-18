# lanza

Un lanzador de aplicaciones para X11 que aparece en pantalla en menos de 3 ms y responde «¿está instalado?» a
scripts y agentes en unos 2 ms. Sin GPU, sin toolkit, sin fontconfig; tres dependencias.

[English](README.md) · La interfaz sale en español cuando `LANG` (o `LC_MESSAGES`, `LC_ALL`) empieza por `es`.

```sh
lanza                 # apps (archivos .desktop)
lanza comandos        # programas del PATH
lanza ventanas        # ventanas abiertas
lanza dmenu -p run    # dmenu: líneas por stdin, la elegida por stdout
lanza query firefox   # sin ventana: si está instalado, dónde, paquete y versión
```

## Por qué lanza

Medido en una laptop Ryzen 7 5825U con i3 y picom; el método y el resto de números están en
[docs/measurements.md](docs/measurements.md) (en inglés). Lo pendiente: [docs/roadmap.md](docs/roadmap.md).

| | lanza | rofi 2.1 | alacritty + bash |
|---|---|---|---|
| de la tecla a la ventana dibujada y lista | **2,6 ms** (apps), 4,5 ms (comandos) | 94 ms | 124-138 ms |
| de Enter al programa elegido corriendo | **1,13 ms** | | 1,58 ms |
| memoria mientras está abierto | **3,1 MB** | 36 MB | 103 MB |
| hilos | 1 (2 mientras carga la lista) | 24 | |
| CPU en reposo | 0 | 0 | |

Frente a escribir el comando en una terminal ya abierta, lanza arranca el programa 0,45 ms antes y con menos teclas:
busca en cualquier parte del nombre, ignora mayúsculas y tildes, y pone primero lo que más usas.

## Para agentes y scripts: `lanza query`

```sh
$ lanza query brave
exact	kind	name	path	package	version	id
1	app	Brave	/usr/bin/brave	brave-bin	1:1.96.61-1	brave-browser.desktop
1	cmd	brave	/usr/bin/brave	brave-bin	1:1.96.61-1	-
```

Una sola llamada responde lo que `which`, el gestor de paquetes y `ls /usr/share/applications` responden entre los
tres: apps gráficas por su nombre visible, genérico o palabras clave; programas del `PATH`; solo lo que este usuario
puede ejecutar; cada ruta comprobada en el momento, con el paquete y la versión que la instalaron (pacman o dpkg).
Tarda 2 ms. También busca por nombre de paquete (`ripgrep` encuentra `rg`). Avisa cuando un programa queda tapado por
otro anterior en el `PATH` (`shadowed`) o está pero este usuario no puede ejecutarlo (`noexec`). Si algo tiene el
nombre exacto, solo imprime esas líneas; si no, la salida va separada por tabuladores y con un tope de 20 líneas: lo
mínimo que un agente necesita leer. `--json` da todos los campos y `-a` todas las coincidencias. No necesita
pantalla, así que funciona por ssh y en sandboxes. Sale con 0 si encontró algo ejecutable y con 1 si no. Antes de
concluir que algo está instalado, mira la columna `exact`: `lanza query code` también devuelve `opencode`. Ayuda (en
inglés, para agentes): `lanza query --help`. Campos y recetas: [docs/query.md](docs/query.md).

## Instalar

Necesita Rust 1.85 o más nuevo y un servidor X.

```sh
cargo build --release
install -Dm755 target/release/lanza ~/.local/bin/lanza
```

i3: `bindsym $mod+d exec --no-startup-id lanza`

picom, para que el desvanecido no retrase la ventana unos 0,36 s: `fade-exclude = [ "class_g = 'lanza'" ];`

## Uso

| tecla | hace |
|---|---|
| escribir | filtra: cada palabra debe aparecer; da igual mayúsculas y tildes |
| ↑ ↓, Ctrl+k/j, Ctrl+p/n | mover |
| Ctrl+w, Ctrl+u | borrar una palabra, vaciar la búsqueda |
| Enter | abrir |
| Ctrl+Enter | abrir en una terminal (`i3-sensible-terminal`) |
| Shift+Enter | ejecutar lo escrito (comandos, dmenu) |
| Tab | siguiente modo |
| Esc, Ctrl+c, clic fuera | cerrar |

| entorno | |
|---|---|
| `LANZA_FONT=/ruta/fuente.ttf` | la fuente; si no, la primera que encuentre de JetBrains Mono, DejaVu Sans Mono, Noto Sans Mono, Liberation Mono. `--font RUTA` hace lo mismo |
| `LANZA_SCALE=1.5` | la escala, de 0,5 a 4; si no, `Xft.dpi / 96`, y si no hay, 1 |
| `LANZA_BACKEND=xrender\|cpu` | cómo dibujar; xrender por defecto, cpu si el servidor no tiene RENDER |

## Desarrollo

`scripts/check.sh` corre todo lo que debe pasar antes de un commit; `lab/run.sh`, las pruebas e2e en un contenedor.
Reglas para cambios, de personas o agentes: [AGENTS.md](AGENTS.md).

## Licencia

MIT. Ver [LICENSE](LICENSE).
