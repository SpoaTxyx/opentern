<div align="center">

<img src="packaging/linux/opentern.svg" width="128" alt="OpenDesk Terminal icon">

# OpenDesk Terminal

**Terminal financiera gratuita y de código abierto: investigación y gráficos en tu propio ordenador.**

**A free, open-source market terminal: research and charts on your own computer.**

</div>

## Qué es

OpenDesk Terminal es una aplicación de escritorio para Windows (también compila
en Linux) que reúne en una sola ventana:

- **Modo Investigación** (en construcción): mercados, criptomonedas,
  macroeconomía, fundamentales, índices propios y fórmulas.
- **Modo Gráficos**: múltiples gráficos, temporalidades, dibujos, indicadores,
  scripts Pine/Luau/JavaScript aislados, alertas, replay y paper trading.

Es local: sin cuenta y sin telemetría. Tus datos, listas y claves API se quedan
en tu PC; solo salen las consultas a los proveedores de datos que uses.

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
  y caché) con tipos, curva, inflación, empleo y spreads, actualizada
  automáticamente; exportable a CSV.
- **Fundamentales de EE. UU.**: SEC EDGAR, sin clave; la SEC recibe tu IP y
  la empresa consultada.

Sin cuenta, sin telemetría y sin puente con terceros: listas, layouts,
alertas, índices propios y claves se quedan en tu PC.

## Estado

En desarrollo activo. Identidad, interfaz en español, modos Investigación y
Gráficos, registro de instrumentos con procedencia, las fuentes anteriores,
el índice propio y la fórmula ratio ya están; sigue el instalador de
Windows.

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

El instalador de Windows (Inno Setup) está en `packaging/windows/`.

## English summary

OpenDesk Terminal is a free, open-source desktop market terminal (Windows
first, also builds on Linux): a research mode (markets, crypto, macro,
fundamentals, custom indices — in progress) and an advanced charting mode
(drawings, indicators, sandboxed Pine/Luau/JavaScript scripts, alerts,
replay, paper trading), sharing symbols, watchlists and layouts. It runs
locally with no account and no telemetry; API keys stay on your computer.

It is an MIT-licensed fork of [Opentern](https://github.com/ahaan-shah/opentern)
(original copyright notice kept in `LICENSE`), hardened by removing the
external-agent panel, unsandboxed Python, LAN transfer, external logo
downloads and the original updater. It is not affiliated with Bloomberg,
TradingView or OpenBB. Market and economic data belong to their providers;
each source will show its provenance, delay and license.
