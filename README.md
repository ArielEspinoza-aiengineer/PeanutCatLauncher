<p align="center">
  <img src="assets/peanut_cat.png" width="112" alt="Logo de PeanutCatLauncher">
</p>

<h1 align="center">PeanutCatLauncher</h1>

<p align="center">
  Tu biblioteca de <b>Steam</b> y <b>Epic Games</b> en un solo lugar, con una interfaz
  al estilo de las plataformas de streaming. Escrito en Rust.
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024-orange?logo=rust">
  <img alt="Windows" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?logo=windows">
  <img alt="egui" src="https://img.shields.io/badge/UI-egui%200.38-blue">
</p>

![Vista cine de PeanutCatLauncher](docs/vista-cine.png)

<p align="center">
  <img src="docs/logros.png" width="720" alt="Ventana de logros de un juego">
</p>

## Qué hace

PeanutCatLauncher detecta los juegos que tienes instalados en Steam y en Epic Games Launcher,
les busca portadas, banners, logos y descripciones, y te deja abrirlos desde una sola ventana.
Los juegos se inician a través de su cliente original, así que los logros, el guardado en la nube
y el overlay siguen funcionando.

## Características

- **Biblioteca unificada**: lee todas tus bibliotecas de Steam (en cualquier disco) y los manifiestos
  de Epic. Filtra automáticamente DLC, runtimes y redistribuibles.
- **Vista cine**: banner en carrusel con el juego destacado, logo, desarrollador y descripción;
  selector *Para ti / Steam / Epic Games*; mosaicos por tienda y categoría; filas horizontales
  (*Seguir jugando*, *Mi lista*, *Para una partida rápida*, *Los más pesados*…).
- **Vista cuadrícula** clásica con portadas verticales y panel de detalles.
- **Arte automático**, sin claves de API:
  - catálogo local de Epic Games Launcher;
  - API pública de la tienda de Steam (los juegos de Epic que también están en Steam se emparejan por nombre);
  - [SteamGridDB](https://www.steamgriddb.com) como respaldo opcional (clave gratuita en *Ajustes*).
- **Carga rápida**: caché de imágenes en disco, reducción de imágenes enormes y un grupo fijo de hilos.
- **Logros de Steam**: cuántos llevas y cuáles faltan, con nombres en español, iconos y fecha.
  Se leen de los archivos locales de Steam (sin clave de API). Los juegos de Epic no los muestran.
- **Actualizaciones**: si Steam o Epic marcan un juego como pendiente, el botón *Jugar* pasa a ser
  *Actualizar* (o *Reanudar* / *Actualizando*) y la portada lleva una etiqueta. En Steam abre la
  página de descargas. En Epic el estado se lee del registro de su launcher, así que es tan
  reciente como la última vez que estuvo abierto. El estado se revisa al volver a la ventana.
- **Firma**: un dibujo a mano en trazos grises tenues que aparece abajo a la derecha al llegar al final del todo.
- **Juegos propios**: botón *Añadir juego* para programas (`.exe`, accesos directos, `.bat`) y
  juegos de emulador (el emulador más la ROM, o una carpeta entera de ROM). Hay plantillas de
  argumentos para DuckStation, PCSX2, Project64, Dolphin, PPSSPP, mGBA, melonDS, RPCS3, Cemu,
  Ryujinx y Citra; se pueden editar. Aparecen en *Mis juegos* con favoritos, portada propia y
  «jugados recientemente». Quitarlos no borra nada del disco. Cada juego puede tener su propia
  portada **vertical** (vista Cuadrícula) y su imagen **horizontal** (filas y banner de la vista Cine),
  en JPG, PNG, WebP, GIF o BMP.
- **Mi lista** (favoritos), juegos ocultos, portadas personalizadas, búsqueda y orden por
  *jugados recientemente*.
- **Iconos** [Material Symbols](https://fonts.google.com/icons) incrustados: sin emojis y sin depender de internet.
- Un solo `.exe` portable, sin dependencias aparte de Windows.

<p align="center">
  <img src="docs/vista-cuadricula.png" width="720" alt="Vista cuadrícula con panel de detalles">
</p>

## Versión accesible para lectores de pantalla

`PeanutCatLauncher-Accesible.exe` es una aplicación aparte, pensada para usarse con **NVDA**
(también Narrador o JAWS) y solo con el teclado. Usa la misma biblioteca, favoritos e historial
que el launcher visual.

- Una sola columna con controles estándar: cuadro de búsqueda, filtros como botones de opción
  y la lista de juegos como botones. Cada juego se lee como
  *"Hollow Knight: Silksong — Steam, jugado hace 7 meses. 30 de 87"*.
- **Anuncios hablados** (región en vivo de UI Automation): número de resultados al buscar,
  filtro elegido, "Iniciando Balatro en Steam", "Añadido a Mi lista"…
- Pantalla de detalles con *Jugar*, la información del juego en un cuadro de texto que se puede
  leer línea a línea, *Mi lista*, *Abrir carpeta*, *Ocultar* y *Volver*.
- Alto contraste, texto grande y un borde amarillo grueso en el control con el foco.

| Tecla | Acción |
|---|---|
| Tab / Mayús+Tab | Moverse entre controles |
| Flechas arriba / abajo | Recorrer la lista de juegos |
| Inicio / Fin, Re Pág / Av Pág | Primer / último juego, saltar de 10 en 10 |
| Una letra (en la lista) | Saltar al siguiente juego que empieza con esa letra |
| Intro o Espacio | Abrir los detalles del juego |
| Ctrl+Intro | Jugar directamente desde la lista |
| Ctrl+F | Ir a la búsqueda |
| Escape | Volver a la lista o borrar la búsqueda |
| Ctrl+más / Ctrl+menos | Cambiar el tamaño del texto |
| F1 | Escuchar la ayuda |

<p align="center">
  <img src="docs/vista-accesible.png" width="640" alt="Versión accesible: lista de juegos con el foco en Balatro">
</p>

## Uso

| Acción | Cómo |
|---|---|
| Jugar | Doble clic en una portada, o selecciónala y pulsa **Enter** / **Jugar** |
| Destacar un juego en el banner | Clic en su portada |
| Más opciones (favorito, carpeta, portada, ocultar) | Clic derecho en una portada |
| Desplazar una fila | Flechas laterales (aparecen al pasar el ratón), arrastrar, o **Mayús + rueda** |
| Buscar | Campo *Buscar* (o **Ctrl+F** en la vista cuadrícula) |
| Quitar la selección | **Esc** |
| Cambiar de vista | Botones *Cuadrícula* / *Vista cine* |
| Añadir un programa o juego de emulador | Botón *Añadir juego* |

## Instalación

### Descargar

Descarga `PeanutCatLauncher.exe` (y, si usas lector de pantalla, `PeanutCatLauncher-Accesible.exe`) desde la sección [**Releases**](https://github.com/ArielEspinoza-aiengineer/PeanutCatLauncher/releases) y ejecútalo. No necesita instalación.

### Compilar desde el código

Requisitos:

- Windows 10 u 11.
- [Rust](https://rustup.rs) estable (edición 2024).
- Si usas el toolchain **GNU** (`x86_64-pc-windows-gnu`) necesitas MinGW-w64, por ejemplo:

  ```powershell
  winget install BrechtSanders.WinLibs.POSIX.UCRT
  ```

  Con el toolchain **MSVC** basta con tener instaladas las Visual Studio Build Tools.

```powershell
git clone https://github.com/ArielEspinoza-aiengineer/PeanutCatLauncher.git
cd PeanutCatLauncher
cargo build --release
```

Los ejecutables quedan en `target\release\`: `PeanutCatLauncher.exe` y `PeanutCatLauncher-Accesible.exe`.
En compilaciones de depuración, `PeanutCatLauncher --list` imprime en consola los juegos detectados.

## Cómo funciona

| | Dónde lee la biblioteca | Cómo lanza el juego |
|---|---|---|
| **Steam** | Registro de Windows → `steamapps/libraryfolders.vdf` → `appmanifest_*.acf` | `steam://rungameid/<appid>` |
| **Epic Games** | `C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests\*.item` | `com.epicgames.launcher://apps/<namespace>:<id>:<app>?action=launch` |

Orden de búsqueda de imágenes para cada juego:

1. Arte que Steam ya tiene descargado en `appcache/librarycache`.
2. Catálogo local de Epic (`Data\Catalog\catcache.bin`).
3. API pública de la tienda de Steam (`IStoreBrowseService/GetItems`).
4. SteamGridDB, si configuraste una clave.
5. Si no hay nada: un fondo de color generado con el nombre del juego.

## Datos que guarda

| Archivo | Contenido |
|---|---|
| `%APPDATA%\PeanutCatLauncher\config.json` | Favoritos, ocultos, portadas personalizadas, vista elegida y clave de SteamGridDB |
| `%APPDATA%\PeanutCatLauncher\art_cache_v2.json` | URLs de arte y descripciones encontradas |
| `%LOCALAPPDATA%\PeanutCatLauncher\cache\images\` | Imágenes descargadas o reducidas (se puede borrar; se vuelve a llenar sola) |

El launcher no envía datos de tu biblioteca a ningún sitio: solo consulta las APIs públicas de
Steam (y SteamGridDB si lo activas) para pedir imágenes por appid o nombre de juego.

## Estructura del proyecto

```
src/
├── main.rs           Arranque de la ventana e icono
├── app.rs            Estado de la app, vista cuadrícula, ajustes, cargado de arte
├── app/cinema.rs     Vista cine: navegación, banner, mosaicos y filas
├── accesible/        App aparte para lectores de pantalla (NVDA)
├── library/
│   ├── achievements.rs Logros de Steam (KeyValues binario)
│   ├── steam.rs      Lectura de bibliotecas y arte local de Steam
│   ├── epic.rs       Lectura de manifiestos de Epic
│   └── vdf.rs        Parser del formato KeyValues (VDF/ACF) de Valve
├── art.rs            Búsqueda de arte: catálogo de Epic, API de Steam, SteamGridDB
├── imgcache.rs       Cargador de imágenes con caché en disco
├── icons.rs          Iconos Material Symbols
└── config.rs         Preferencias del usuario
assets/               Icono de la app y fuentes de iconos
build.rs              Incrusta el icono y los metadatos en el .exe
```

## Créditos

- Interfaz con [egui / eframe](https://github.com/emilk/egui).
- Iconos: [Material Symbols Rounded](https://fonts.google.com/icons) de Google, licencia Apache 2.0
  (ver [`assets/fonts/LICENSE-MaterialSymbols.txt`](assets/fonts/LICENSE-MaterialSymbols.txt)).
- Arte de los juegos: Steam, Epic Games y la comunidad de [SteamGridDB](https://www.steamgriddb.com).

## Aviso

Proyecto personal sin relación con Valve, Epic Games ni Google. Steam y Epic Games son marcas de sus
respectivos dueños; las portadas y logos de los juegos pertenecen a sus editores.
