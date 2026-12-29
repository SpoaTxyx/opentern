# Mercados/global (pieza 32)

## Auditoría previa

Ya existía: EE. UU. diario Twelve Data (`TD:`, ETF SPY/QQQ/DIA/IWM),
Europa/IBEX EODHD (`EOD:`, ETF IBEX), divisas fixing BCE, energía
EIA (metales/agricultura FMI en PR #48), bonos Tesoro `UST:`,
deuda FiscalData `FD:`, amplitud local en PR #52 y catálogo de
proveedores. Hueco: ninguna vista mundo/regiones; buscar un ETF
global exigía conocer el ticker y pasar por la búsqueda remota
explícita de Twelve Data.

## Qué entra

Doce atajos `TD:` de ETF cotizados en EE. UU., buscables en local
sin gastar crédito y con botón en Ajustes → Proveedores de datos
(misma lista `INDEX_ETFS`, sin pantalla nueva): VT y ACWI (mundo),
VXUS (mundo sin EE. UU.), EFA (desarrollados sin EE. UU.), EEM
(emergentes), VGK (Europa), EWJ (Japón), EWY (Corea del Sur),
MCHI (China), INDA (India), EWZ (Brasil) e ILF (Latinoamérica).

- Etiqueta siempre ETF que sigue un índice, nunca el índice
  oficial MSCI/FTSE/S&P ni cotización local en moneda local:
  precio diario en USD de la cotización de EE. UU.
- Términos: los ya verificados de Twelve Data Basic (2026-12-26),
  uso interno/personal, guardado local `personal_only`, sin
  exportar ni redistribuir. Abrir un atajo = 1 crédito
  `time_series`, dentro del ledger de 800/día y 8/min ya vigente.
  Sin fuente, clave ni coste nuevos.
- Usables en gráfico y como pata de ratio/fórmula (p. ej.
  `TD:EEM/TD:SPY`, emergentes frente a EE. UU.).

## Qué no entra

Índices oficiales MSCI/FTSE (licencia de pago, sin vía gratuita
limpia), bolsas locales asiáticas/latinoamericanas en moneda
local (EODHD Free es Europa y solo 20 llamadas/día; Twelve Data
Basic de esta pieza es EE. UU.), intradía y puerta nueva en el
menú Mercados (evita conflictos con las piezas 29/31 en curso;
la puerta «Acciones e índices» y el buscador ya llegan aquí).
