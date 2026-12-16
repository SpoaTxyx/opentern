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

## Estado

En desarrollo activo. La identidad, la interfaz en español por defecto y la
base de gráficos ya están; el modo Investigación y los adaptadores de datos
(BCE, Eurostat, FRED, SEC) son los siguientes pasos. El binario y las carpetas
de datos conservan de momento el nombre interno `opentern` por compatibilidad.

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
