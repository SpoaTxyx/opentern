# Derivadas macro locales / Local macro transformations

Transformaciones calculadas en el propio ordenador sobre las
series ya guardadas en `history.db`. Sin fuente nueva, sin clave,
sin petición de red: nada sale del PC. Se calculan al vuelo al
graficar, no se guardan en la base y no se exportan, así que una
serie `personal_only` (FRED, BGeometrics, …) transformada sigue
sin salir en el CSV y conserva los términos de su origen, que la
procedencia del gráfico muestra junto a la fórmula y la ventana
(«Derived locally · …»).

## Sintaxis

Sufijo sobre cualquier símbolo de la base local; también vale
como pata de ratio/fórmula:

| Sufijo | Qué es | Ejemplo |
| --- | --- | --- |
| `.YOY` | Variación interanual %: `100 × (x / x hace 12 meses − 1)` | `FRED:CPIAUCSL.YOY` inflación IPC EE. UU.; `ESTAT:HICP_ES.YOY` inflación España |
| `.3MANN` | Variación 3 meses anualizada %: `100 × ((x / x hace 3 meses)^4 − 1)` | `FRED:PCEPILFE.3MANN` PCE subyacente; en trimestral es el QoQ anualizado |
| `.Z10Y` | Z-score sobre la ventana móvil de hasta 10 años | `UST:2S10S.Z10Y`, `FRED:UNRATE.Z10Y` |
| `.PCTL10Y` | Percentil 0–100 sobre la misma ventana | `FRED:BAMLH0A0HYM2.PCTL10Y` |

En el buscador aparecen las variantes que encajan con la
frecuencia de cada serie del catálogo (mensual/trimestral/semanal:
las cuatro; diaria: z-score y percentil, porque una variación %
de un tipo o un spread se lee mal). Escribir el sufijo a mano
funciona sobre cualquier serie guardada; si el histórico no da
para calcularlo, el gráfico lo dice en vez de inventar puntos.

## Criterio de huecos y frecuencia (sin interpolación silenciosa)

- `.YOY` / `.3MANN` comparan contra la última observación
  guardada en o antes de la fecha de hace 12 / 3 meses
  calendario, solo si está dentro de la tolerancia de la
  frecuencia (diaria/semanal 10 días, mensual 20, trimestral 45,
  anual 60; siempre menos de un periodo). Si falta ese periodo,
  el punto no se dibuja: nunca se compara en silencio contra un
  periodo más viejo ni se interpola.
- La variación % exige nivel usable (anterior > 0, actual ≥ 0):
  un spread que cruza cero no tiene variación % y no se inventa.
- `.Z10Y` / `.PCTL10Y` usan la ventana de hasta 10 años
  calendario que acaba en cada punto (más corta mientras el
  histórico guardado lo sea), con mínimo de 24 observaciones;
  el z-score usa desviación típica poblacional y se omite si es
  cero. El percentil es el % de observaciones de la ventana
  menores o iguales que el valor actual.
- Revisiones: se lee cada periodo en su último vintage guardado,
  igual que al graficar la serie origen. No es una transformación
  en tiempo real (con el dato tal como se publicó primero).

## Qué ya existía y no se duplica

Ratios/fórmulas e índices propios (Laboratorio), spreads y
breakevens del Tesoro (`UST:2S10S`, `UST:BE10Y`…), prima
España–Alemania y cruces BCE derivados, derivadas on-chain
(MVRV, NUPL, precio realizado) y velas 15 min derivadas a
1h/4h/diario/semanal. Esto añade solo la capa genérica que
faltaba: transformar cualquier serie macro guardada sin crear
una serie nueva por cada combinación.

## Fuera de este corte

Ventanas configurables (5 años, histórico completo), medias
móviles de la propia serie transformada como símbolo (ya están
los indicadores del gráfico), transformaciones sobre velas de
mercado (TD/EOD/cripto, que no viven en `history.db`) y
exportación de transformadas (deliberado: no salen).
