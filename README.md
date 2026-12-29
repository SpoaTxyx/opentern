<div align="center">

<img src="packaging/linux/opentern.svg" width="128" alt="OpenDesk Terminal icon">

# OpenDesk Terminal

**Terminal financiera personal y local: investigación y gráficos en tu propio ordenador.**

**A personal, local market terminal: research and charts on your own computer.**

</div>

## Qué es

OpenDesk Terminal es una aplicación de escritorio para Windows (también compila
en Linux) que reúne en una sola ventana:

- **Modo Investigación** (en construcción): mercados, criptomonedas,
  macroeconomía, fundamentales, índices propios y fórmulas.
- **Modo Gráficos**: múltiples gráficos, temporalidades, dibujos, indicadores,
  scripts Pine/Luau/JavaScript aislados, alertas, replay y paper trading.

Es un **proyecto personal, solo para su dueño**: no se distribuye ni se
comercializa, y no se publican releases públicas. GitHub se usa solo como
herramienta de trabajo y compilación (CI); el repositorio es público porque
es un fork de un proyecto público. Es local: sin cuenta y sin telemetría.
Tus datos, listas y claves API se quedan en tu PC; solo salen las consultas
a los proveedores de datos que uses.

## Origen y licencia

OpenDesk Terminal es un **fork de [Opentern](https://github.com/ahaan-shah/opentern)**,
con licencia MIT. Se conserva el aviso de copyright original (ver `LICENSE`) y
las licencias de terceros en `THIRD-PARTY-LICENSES.txt`. Sobre esa base se han
retirado el agente que lanzaba programas externos, Python sin aislar, la
transferencia por red local, la descarga externa de logos y el actualizador
original; y se está construyendo la capa de investigación y datos.

No está afiliado a Bloomberg, TradingView ni OpenBB, ni usa su código, marca o
recursos. Los datos de mercado y macroeconomía pertenecen a sus proveedores;
cada fuente mostrará su procedencia, retraso y licencia.

## Fuentes de datos y privacidad

Cada instrumento muestra su fuente y su retraso en la leyenda del gráfico y
en Investigación. Prioridad de la primera versión: EE. UU. + cripto + macro.

- **Cripto**: Binance (y otros exchanges) públicos, sin clave, en tiempo
  real. Es el precio de ese exchange, no un consolidado. El proveedor recibe
  tu IP y los símbolos que consultas.
- **Acciones de EE. UU.**: Alpaca con tus claves gratuitas (tiempo real IEX;
  SIP si tu plan lo incluye) o, sin claves, Yahoo Finance no oficial, que
  puede ir retrasado y se etiqueta como tal.
- **Macro de EE. UU.**: FRED (Reserva Federal de San Luis) con tu clave
  gratuita, guardada en el llavero del sistema y enviada solo a FRED. La app
  mantiene una base histórica local propia (`history.db`, separada de ajustes
  y caché) con **99 series de ciclo** —recesión NBER y regla de Sahm, empleo,
  crecimiento, inflación, tipos y curva, crédito y estrés, vivienda,
  liquidez, dólar, petróleo y S&P 500—, cada una con su fuente original,
  licencia, frecuencia, unidades y notas visibles en la app. Se actualiza
  automáticamente en segundo plano (con pausas, sin bloquear la interfaz),
  guarda la fecha de publicación/revisión de cada valor y se puede exportar
  a CSV para tu propio análisis. Es tu base personal en tu PC: no se
  comparte ni se republica. Avisos de licencia que conviene saber: el spread
  high yield de ICE solo tiene unos 3 años en FRED desde abril de 2026 (para
  historia larga de crédito está el spread Baa de Moody's, desde 1986) y el
  S&P 500 de FRED ronda los 10 años. This product uses the FRED® API but is
  not endorsed or certified by the Federal Reserve Bank of St. Louis. Esto
  describe el uso previsto —personal y local—, no es una garantía jurídica:
  mandan los términos de FRED y la licencia de cada serie.
- **Fundamentales de EE. UU.**: SEC EDGAR, sin clave; la SEC recibe tu IP, la
  empresa consultada y el correo de contacto que exige a quien la consulta
  (lo escribes tú en la página Empresa y solo se guarda en este ordenador).

Sin cuenta, sin telemetría y sin puente con terceros: listas, layouts,
alertas, índices propios y claves se quedan en tu PC.

## Estado

En desarrollo activo. Identidad, interfaz en español, modos Investigación y
Gráficos, registro de instrumentos con procedencia, las fuentes anteriores,
el índice propio, la fórmula ratio y el instalador de Windows ya están. La
primera versión propia es la **0.1.0**.

## Instalar en Windows

Hay dos formas, ambas para Windows x64 y sin firmar (ver SmartScreen más
abajo):

- **Instalador**: `Opentern-windows-setup.exe`. Instala solo para tu
  usuario, sin pedir permisos de administrador, en
  `%LOCALAPPDATA%\Programs\Opentern`, con acceso en el menú Inicio.
  Actualizar es instalar encima: tus datos no se tocan.
- **Portable**: `Opentern-windows-x64.zip`. Descomprime donde quieras y
  ejecuta `opentern.exe`; no instala nada. Tus datos se guardan igual en
  `%APPDATA%\opentern`, así que portable e instalador comparten espacio de
  trabajo.

Cómo obtenerlos (sin publicar nada): desde **Actions → Release → Run
workflow** en GitHub, que compila sin publicar; al terminar, el artefacto
`windows` de esa ejecución contiene el instalador y los zips. Requiere
iniciar sesión en GitHub y el artefacto caduca a los 90 días. No se
publican releases públicas: es una herramienta personal.

La ejecución completa puede salir en rojo aunque el artefacto `windows`
se haya generado: los jobs de Linux fallan al lanzar
`scripts/package-linux.sh` (perdió el bit ejecutable en una subida y el
conector no puede restaurarlo) y el de macOS puede quedarse sin runner.
Lo que importa es que el job `windows` salga en verde; entonces el
artefacto `windows` está abajo en la página de la ejecución, listo para
descargar. El job `publish` no corre en lanzamientos manuales, como debe
ser.

También se puede generar el instalador de Windows desde Linux, sin GitHub
Actions, con `scripts/package-windows-cross.sh`: se instala encima del
anterior y conserva tus datos.

### SmartScreen

El instalador y el ejecutable **no están firmados** con un certificado de
pago, así que Windows SmartScreen avisará la primera vez («Windows protegió
tu PC»). Si descargaste el archivo de este repositorio, pulsa **Más
información → Ejecutar de todas formas**. Es el aviso habitual de cualquier
programa nuevo sin firma; el código es abierto y puedes compilarlo tú.

### Primera prueba

- Al abrirla arranca en **español**. Arriba tienes el selector
  **Investigación / Gráficos** (también Alt+M); el símbolo y las listas se
  comparten entre modos. Para pasarla a **inglés**, pulsa **EN** en la
  barra superior, junto a Ajustes (vuelve con **ES**); el cambio es al
  momento, conserva layout y símbolo, y se recuerda entre arranques. El
  selector completo está en **Ajustes → General → Idioma**.
- La cripto funciona sin claves. Para la macro de EE. UU., crea una clave
  gratuita en https://fredaccount.stlouisfed.org (API Keys) y pégala en
  **Ajustes → Proveedores de datos**. Se guarda solo en el llavero de tu
  PC y solo se envía a FRED; sin clave, todo lo demás funciona igual.
- Cada gráfico etiqueta su **fuente y retraso**. Qué sale de tu PC y a
  quién está en «Fuentes de datos y privacidad», más arriba: en resumen,
  cada proveedor recibe tu IP y los símbolos o series que consultas; tus
  listas, layouts, alertas, índices y claves no salen del PC. Sin cuenta
  y sin telemetría.
- Prueba tu **índice propio** (Índices → Nuevo índice) y un **ratio**
  escribiendo `AAPL/SPY` o `BTCUSDT/ETHUSDT` en el buscador. En
  Investigación tienes el mapa de mercados, los **tableros macro**
  (EE. UU., zona euro, España, mundo y cripto), las **curvas de
  tipos** comparadas con las de otras fechas y las **cuentas de
  empresas** de EE. UU. según la SEC. Qué funciones de terminal faltan y en qué
  orden: `docs/hoja-de-ruta-terminal.md`.

### Desinstalar

Desde Configuración → Aplicaciones → OpenDesk Terminal, o borrando la
carpeta del portable. Desinstalar **conserva** tu espacio de trabajo en
`%APPDATA%\opentern` (layouts, listas, base histórica `history.db`); borra
esa carpeta a mano si quieres eliminarlo todo. Las claves API están en el
llavero de Windows (Administrador de credenciales), no en esa carpeta.

## Índice propio y ratio

- **Índice propio**: en Índices → Nuevo índice, nombre y componentes
  (buscador o una lista entera). Equiponderado por defecto —también
  capitalización flotante o total—, base 100 el primer día con precio de
  todos los componentes; un componente sin precio un día cuenta a su
  último cierre, y cambiar componentes o ponderación no hace saltar el
  nivel. Se grafica, busca y alerta como cualquier símbolo, con su
  metodología y procedencia visibles.
- **Ratio**: en el buscador, `A/B` —por ejemplo `AAPL/SPY`,
  `BTCUSDT/ETHUSDT`, tu índice entre `SPY` o una acción entre una serie
  macro `FRED:DGS10`—. Ambas patas necesitan datos en los mismos
  instantes; la etiqueta de fuente muestra los componentes y el retraso
  heredado, el peor de las patas. El binario y las carpetas de datos conservan de
momento el nombre interno `opentern` por compatibilidad.

## Compilar

Requiere Rust estable ≥ 1.89:

```sh
cargo build --release --locked
```

El instalador de Windows (Inno Setup) está en `packaging/windows/` y lo
genera `scripts/package-windows.ps1`, que antes regenera los iconos
binarios desde el diseño SVG con `scripts/make-icons.py` (Python puro, sin
dependencias). El workflow `Release` de GitHub Actions se lanza a mano
para compilar instalador y portables como artefacto privado de la
ejecución, sin publicar releases.

## English summary

OpenDesk Terminal is a personal, local desktop market terminal (Windows
first, also builds on Linux), built for its owner alone and never
distributed or sold: a research mode (markets, crypto, macro,
fundamentals, custom indices) and an advanced charting mode (drawings,
indicators, sandboxed Pine/Luau/JavaScript scripts, alerts, replay, paper
trading), sharing symbols, watchlists and layouts. It runs locally with
no account and no telemetry; data and API keys stay on your computer.
This product uses the FRED® API but is not endorsed or certified by the
Federal Reserve Bank of St. Louis.

It is an MIT-licensed fork of [Opentern](https://github.com/ahaan-shah/opentern)
(original copyright notice kept in `LICENSE`), hardened by removing the
external-agent panel, unsandboxed Python, LAN transfer, external logo
downloads and the original updater. It is not affiliated with Bloomberg,
TradingView or OpenBB. Market and economic data belong to their providers;
each source will show its provenance, delay and license.
